//! Settings' lines for a book's password, Touch ID and price refresh.
//!
//! Keys: `settings/password` (the line), `settings/set-password`, `settings/change-password`,
//! `settings/remove-password`, `settings/lock-now`, `settings/touch-id` (the switch),
//! `settings/password-info`; `settings/prices` (the line) with `settings/prices-on` (the
//! switch) and `settings/prices-info`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Kit, Switch};

use super::info;
use crate::app::App;
use crate::books::Busy;
use crate::books::lock::{NO_RECOVERY, PasswordStep, clock_words};

fn small(label: &str) -> rune_kit::Button {
    crate::ui::buttons::section_action(label.to_owned())
}

/// The "Password" line of "This book".
pub fn password(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let Some(sec) = s.security() else {
        let set = small("Set password\u{2026}").on_press(|s: &mut App, _: &mut Tx| s.open_password_form(PasswordStep::Set)).build(k).key("settings/set-password");
        let about = format!("A password encrypts this book's file. One password per book; each book can have its own or none. {NO_RECOVERY}");
        return row()
            .gap(10.0)
            .items_center()
            .flex_wrap()
            .child(text("None: the file isn't encrypted.").font(k.ty.ui).color(k.c.text_base))
            .child(set)
            .child(info(s, k, layer, "settings/password-info", "About passwords", &about));
    };
    // When it asks again: on a timer from its unlock, or only when the app next opens.
    let again = match sec.locks_at(s.books.lock_after) {
        Some(at) => format!("Encrypted. Unlocked on this Mac until {}.", clock_words(at, s.vault_now())),
        None => "Encrypted. Asks for its password every time the app opens.".to_owned(),
    };
    let change = small("Change password\u{2026}").on_press(|s: &mut App, _: &mut Tx| s.open_password_form(PasswordStep::Change)).build(k).key("settings/change-password");
    let remove = small("Remove password\u{2026}").on_press(|s: &mut App, _: &mut Tx| s.open_password_form(PasswordStep::Remove)).build(k).key("settings/remove-password");
    let lock = small("Lock now").icon(&crate::ui::icons::LOCK).on_press(|s: &mut App, _: &mut Tx| s.lock_now()).build(k).key("settings/lock-now");
    let about = format!(
        "This book's file is encrypted with its password. It stays unlocked on this Mac for the time set under This Mac, then asks again. Lock now asks at once. With Touch ID on, a fingerprint opens the book in place of the password on this Mac; the password is still what opens it on another Mac or from a backup. {NO_RECOVERY}"
    );
    let state = row()
        .gap(6.0)
        .items_center()
        .child(text(again).font(k.ty.ui).color(k.c.text_base).wrap().shrink().min_w(0.0).key("settings/password-state"))
        .child(info(s, k, layer, "settings/password-info", "About this book's password", &about));
    let touch_id: El = if sec.can_touch_id {
        let on = sec.touch_id;
        // Turning it on asks for a fingerprint (on the store's thread): the switch waits.
        let asking = matches!(s.books.busy, Some(Busy::TouchId(_)));
        let mut switch = Switch::new(on).label(if asking { "Unlock with Touch ID (waiting for a fingerprint\u{2026})" } else { "Unlock with Touch ID" });
        if !asking {
            switch = switch.on_toggle(move |s: &mut App| s.set_touch_id(!on));
        }
        switch.build(k).key("settings/touch-id")
    } else {
        text("Touch ID isn't available on this Mac.").font(k.ty.small).color(k.c.text_muted).key("settings/touch-id-unavailable")
    };
    col().gap(8.0).child(state).child(row().gap(8.0).flex_wrap().child(change).child(remove).child(lock)).child(touch_id)
}

/// The "Prices" line of "This book": the app's only network access, on a switch that is off
/// until the owner turns it on. What is sent, and to whom, is behind the "i".
pub fn prices(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let on = s.data.prices_on();
    let switch = Switch::new(on).label("Refresh prices from the internet").on_toggle(move |s: &mut App| s.set_prices_on(!on)).build(k).key("settings/prices-on");
    row()
        .gap(6.0)
        .items_center()
        .child(switch)
        .child(info(s, k, layer, "settings/prices-info", "About refreshing prices", &crate::prices::statement()))
}
