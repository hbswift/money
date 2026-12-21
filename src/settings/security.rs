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

/// What a switch does when pressed.
type Toggle = Box<dyn Fn(&mut App)>;

/// A switch with its words after it, in the page's own type (the kit draws a switch's label
/// small and before it). The switch is keyed `key` and named `label`; `toggle` is left out
/// while it can't be pressed.
fn switch(k: &Kit, key: &str, on: bool, label: &str, toggle: Option<Toggle>) -> El {
    let mut control = Switch::new(on).label(label.to_owned()).hide_label().disabled(toggle.is_none());
    if let Some(toggle) = toggle {
        control = control.on_toggle(move |s: &mut App| toggle(s));
    }
    row()
        .gap(8.0)
        .items_center()
        .child(control.build(k).key(key.to_owned()))
        .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_base).a11y_hidden())
}

/// The "Password" line of "This book".
pub fn password(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let Some(sec) = s.security() else {
        let set = small("Set password\u{2026}").disabled(crate::ui::edits::locked()).on_press(|s: &mut App, _: &mut Tx| s.open_password_form(PasswordStep::Set)).build(k).key("settings/set-password");
        let about = format!("A password encrypts this book's file. One password per book; each book can have its own or none.\n{NO_RECOVERY}");
        return row()
            .gap(10.0)
            .items_center()
            .flex_wrap()
            .child(text("None: the file isn't encrypted.").font(k.ty.ui).color(k.c.text_base))
            .child(set)
            .child(info(s, k, layer, "settings/password-info", "About passwords", &about));
    };
    // The deadline moves with activity in this book. The every-launch choice has no timer.
    let again = match sec.locks_at(s.books.lock_after) {
        _ if s.books.idle_due || s.books.system_lock => "Encrypted. Money couldn't lock this book and will try again.".to_owned(),
        Some(at) => format!("Encrypted. Unlocked until {} if left idle.", clock_words(at, s.vault_now())),
        None => "Encrypted. Unlock again every time the app opens.".to_owned(),
    };
    let change = small("Change password\u{2026}").disabled(crate::ui::edits::locked()).on_press(|s: &mut App, _: &mut Tx| s.open_password_form(PasswordStep::Change)).build(k).key("settings/change-password");
    let remove = crate::ui::buttons::build_danger(
        crate::ui::buttons::row_danger("Remove password\u{2026}").on_press(|s: &mut App, _: &mut Tx| s.open_password_form(PasswordStep::Remove)),
        k,
    ).key("settings/remove-password");
    let lock = small("Lock now").icon(&crate::ui::icons::LOCK).on_press(|s: &mut App, _: &mut Tx| s.lock_now()).build(k).key("settings/lock-now");
    let about = format!(
        "This book's password encrypts its file. Set how long it can sit idle under This Mac. It also locks when this Mac locks or sleeps, or when you choose Lock now.\nTouch ID can open this book on this Mac. On another Mac or when restoring a backup, you need the password.\n{NO_RECOVERY}"
    );
    let state = row()
        .gap(6.0)
        .items_center()
        .child(text(again).font(k.ty.ui).color(k.c.text_base).wrap().shrink().min_w(0.0).key("settings/password-state"))
        .child(info(s, k, layer, "settings/password-info", "About this book's password", &about));
    // Shown while it is on even when no fingerprint can be asked for just now (the lid shut,
    // an outside keyboard): turning it off needs none, and it is the only way to.
    let touch_id: El = if sec.can_touch_id || sec.touch_id {
        let on = sec.touch_id;
        // Turning it on asks for a fingerprint (on the store's thread): the switch waits.
        let asking = matches!(s.books.busy, Some(Busy::TouchId(_)));
        let label = if asking { "Unlock with Touch ID (waiting for a fingerprint\u{2026})" } else { "Unlock with Touch ID" };
        let toggle: Option<Toggle> = if asking || s.folder_read_only() { None } else { Some(Box::new(move |s: &mut App| s.set_touch_id(!on))) };
        switch(k, "settings/touch-id", on, label, toggle)
    } else {
        text("Touch ID isn't available on this Mac.").font(k.ty.small).color(k.c.text_muted).key("settings/touch-id-unavailable")
    };
    col().gap(8.0).child(state).child(row().gap(8.0).flex_wrap().child(change).child(remove).child(lock)).child(touch_id)
}

/// The "Prices" line of "This book": the app's only network access, on a switch that is off
/// until the owner turns it on. What is sent, and to whom, is behind the "i".
pub fn prices(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let on = s.data.prices_on();
    // The switch is saved in the book: off in a book that can't be changed.
    let toggle: Option<Toggle> = (!crate::ui::edits::locked()).then(|| Box::new(move |s: &mut App| s.set_prices_on(!on)) as Toggle);
    let switch = switch(k, "settings/prices-on", on, "Refresh prices from the internet", toggle);
    row()
        .gap(6.0)
        .items_center()
        .child(switch)
        .child(info(s, k, layer, "settings/prices-info", "About refreshing prices", &crate::prices::statement()))
}
