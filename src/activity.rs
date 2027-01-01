//! Check the book before input reaches a control. Rune's `last_input` also counts
//! pointer movement and modifier syncs when a window takes focus, so it can't tell
//! us when the book was last used. The window-wide key capture in `main` handles
//! keystrokes, including the standard Edit menu. Money's own menu handles its
//! commands in `menu::run`, even when AppKit took their shortcuts.

use rune::{Ime, TouchPhase, Tx, WheelDelta, WindowEvent};

use crate::app::App;

/// Leave window commands to the host, even during a lock. Closing or minimizing
/// the window is not activity in the book.
pub fn key_event(s: &mut App, fallback: Option<rune::KeyFallback>) -> bool {
    let blocked = !matches!(fallback, Some(rune::KeyFallback::Close | rune::KeyFallback::Minimize)) && s.record_activity();
    if !blocked && s.remember_view {
        let now = crate::model::Date::today();
        if now != s.today {
            s.roll_date(now);
        }
    }
    blocked
}

/// Native events outside key capture. Return true to stop a late event before
/// Rune routes it to the page, a menu or a focused field.
pub fn window_event(s: &mut App, event: &WindowEvent, tx: &mut Tx) -> bool {
    if let WindowEvent::Focused(focused) = event {
        s.window_focused = *focused;
        if *focused {
            s.lock_if_time_is_up();
            if !s.cover_book() {
                // Files put back in Finder meanwhile show again.
                s.look_for_receipts();
                if s.remember_view {
                    let now = crate::model::Date::today();
                    if !s.roll_date(now) {
                        s.run_due_schedules();
                    }
                } else if s.due_check_pending {
                    s.run_due_schedules();
                }
            }
        }
    }
    let input = match event {
        WindowEvent::PointerButton { .. }
        | WindowEvent::Touch { phase: TouchPhase::Started | TouchPhase::Ended, .. }
        | WindowEvent::DoubleTapGesture { .. }
        | WindowEvent::Ime(Ime::Select(_)) => true,
        WindowEvent::Ime(Ime::Preedit(text, ..) | Ime::Commit(text)) => !text.is_empty(),
        WindowEvent::Wheel { delta: WheelDelta::Lines { dx, dy } | WheelDelta::Points { dx, dy }, .. } => *dx != 0.0 || *dy != 0.0,
        WindowEvent::PinchGesture { delta, .. } => *delta != 0.0,
        WindowEvent::RotationGesture { delta, .. } => *delta != 0.0,
        _ => false,
    };
    if input {
        if s.record_activity() {
            // A button held across the deadline must not leave a pending click.
            tx.cancel_pointer();
            return true;
        }
        if s.remember_view {
            let now = crate::model::Date::today();
            if now != s.today {
                s.roll_date(now);
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "activity_tests.rs"]
mod tests;
