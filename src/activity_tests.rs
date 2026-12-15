//! The native host sends WindowEvents before Rune's widgets. Its headless runtime
//! drives keys normally but skips native events, so call that same hook explicitly.

use rune::{GesturePhase, Ime, Key, KeyEvent, Mods, PointerButton, Runtime, WheelDelta, WindowEvent};

use super::window_event;
use crate::app::{App, Route};
use crate::books::lock_tests::{launch, with_private};
use crate::books::vault::{LockAfter, Vault};
use crate::testutil::{frames, settle, type_text};

fn deadline(rt: &Runtime<App>) -> Option<u64> {
    rt.state.security()?.locks_at(rt.state.books.lock_after)
}

fn dispatch(rt: &mut Runtime<App>, event: WindowEvent) -> bool {
    let mut blocked = false;
    rt.update(|s, tx| blocked = window_event(s, &event, tx));
    blocked
}

fn press() -> WindowEvent {
    WindowEvent::PointerButton { button: PointerButton::Primary, pressed: true, position: Some((30.0, 40.0)), mods: Mods::default() }
}

#[test]
fn navigation_the_native_menu_and_typing_in_a_dialog_restart_the_clock() {
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::Minutes15);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    let nine = vault.now();
    assert_eq!(deadline(&rt), Some(nine + 15 * 60));

    vault.set_now(nine + 14 * 60);
    rt.key(KeyEvent { key: Key::Command('2'), mods: Mods::CMD });
    frames(&mut rt, 2);
    assert_eq!(rt.state.route, Route::NetWorth);
    assert_eq!(deadline(&rt), Some(nine + 29 * 60));

    vault.set_now(nine + 28 * 60);
    let command = crate::menu::COMMANDS.iter().find(|c| c.id == "go-expenses").unwrap_or_else(|| panic!("Expenses command"));
    rt.update(|s, tx| crate::menu::run(s, command, tx));
    assert_eq!(rt.state.route, Route::Expenses);
    assert_eq!(deadline(&rt), Some(nine + 43 * 60));

    rt.update(|s, _| s.open_rename_book("Private"));
    frames(&mut rt, 3);
    rt.click("books/rename/name");
    frames(&mut rt, 2);
    vault.set_now(nine + 42 * 60);
    type_text(&mut rt, "x");
    assert!(rt.state.books.rename.as_ref().is_some_and(|r| r.name.value().contains('x')));
    assert_eq!(deadline(&rt), Some(nine + 57 * 60));
}

#[test]
fn clicks_scroll_and_ime_count_but_hover_focus_and_redraws_do_not_and_a_late_press_is_consumed() {
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::Minutes15);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    let start = vault.now();
    let mods = Mods::default();
    for event in [
        press(),
        WindowEvent::Wheel { delta: WheelDelta::Points { dx: 0.0, dy: -12.0 }, phase: GesturePhase::Moved, mods },
        WindowEvent::Wheel { delta: WheelDelta::Lines { dx: 1.0, dy: 0.0 }, phase: GesturePhase::Moved, mods },
        WindowEvent::Ime(Ime::Commit("é".into())),
    ] {
        vault.set_now(vault.now() + 60);
        assert!(!dispatch(&mut rt, event));
        assert_eq!(deadline(&rt), Some(vault.now() + 15 * 60));
    }
    let expiry = start + 19 * 60;
    vault.set_now(expiry - 1);
    for event in [
        WindowEvent::PointerMoved { x: 1.0, y: 2.0, physical_x: 1.0, physical_y: 2.0, mods },
        WindowEvent::Focused(true),
        WindowEvent::ModifiersChanged(mods),
        WindowEvent::Ime(Ime::Enabled),
        WindowEvent::Wheel { delta: WheelDelta::Points { dx: 0.0, dy: 0.0 }, phase: GesturePhase::Ended, mods },
    ] {
        assert!(!dispatch(&mut rt, event));
    }
    frames(&mut rt, 3);
    assert_eq!(deadline(&rt), Some(expiry));
    vault.set_now(expiry + 1);
    assert!(dispatch(&mut rt, press()), "the expired page must not receive this click");
    settle(&mut rt);
    assert!(rt.state.is_locked());
}

#[test]
fn closing_and_minimizing_do_not_extend_the_window_or_trap_a_late_close() {
    use rune::{KeyFallback, PhysicalInput, PhysicalKeyCode};
    let vault = Vault::scripted(false);
    vault.set_policy(LockAfter::Minutes15);
    let dir = with_private(&vault);
    let mut rt = launch(&dir, Some("Private"), &vault);
    let start = vault.now();
    for (when, code, letter, fallback) in [
        (840, PhysicalKeyCode::KeyM, 'm', KeyFallback::Minimize),
        (850, PhysicalKeyCode::KeyW, 'w', KeyFallback::Close),
        (900, PhysicalKeyCode::KeyW, 'w', KeyFallback::Close),
    ] {
        vault.set_now(start + when);
        rt.update(|s, _| assert!(!super::key_event(s, Some(fallback))));
        rt.physical_key_input_with_fallback(
            PhysicalInput::Key { key: code, mods: Mods::CMD, pressed: true, repeat: false, text: None, consumed_mods: Default::default() },
            KeyEvent { key: Key::Command(letter), mods: Mods::CMD }, Some(letter), fallback,
        );
        rt.frame(0.0);
        if when < 900 {
            assert_eq!(deadline(&rt), Some(start + 900));
        }
    }
    settle(&mut rt);
    assert!(rt.state.is_locked());
}
