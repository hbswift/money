//! Settings for a book's password and for how long books stay unlocked on this Mac.
//!
//! Keys: `settings/password` (the line), `settings/set-password`, `settings/change-password`,
//! `settings/remove-password`, `settings/lock-now`, `settings/touch-id`; `settings/mac` (the
//! card) with `settings/lock-after`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Checkbox, Kit, Select};

use crate::app::App;
use crate::books::lock::{NO_RECOVERY, PasswordStep, clock_words};
use crate::books::vault::LockAfter;
use crate::model::prices::Service;
use crate::ui::card;

fn small(label: &str) -> rune_kit::Button {
    crate::ui::buttons::section_action(label.to_owned())
}

/// The "Password" line of "This book".
pub fn password(s: &App, k: &Kit) -> El {
    let Some(sec) = s.security() else {
        let set = small("Set password\u{2026}").on_press(|s: &mut App, _: &mut Tx| s.open_password_form(PasswordStep::Set)).build(k).key("settings/set-password");
        return col()
            .gap(6.0)
            .child(row().gap(10.0).items_center().child(text("None: the file isn't encrypted.").font(k.ty.ui).color(k.c.text_base)).child(set))
            .child(text("A password encrypts this book's file. One password per book; each book can have its own or none.").font(k.ty.small).color(k.c.text_muted).wrap());
    };
    // When it asks again: on a timer from its unlock, or only when the app next opens.
    let again = match sec.locks_at(s.books.lock_after) {
        Some(at) => format!("Encrypted. Unlocked on this Mac until {}.", clock_words(at, s.vault_now())),
        None => "Encrypted. Asks for its password every time the app opens.".to_owned(),
    };
    let change = small("Change password\u{2026}").on_press(|s: &mut App, _: &mut Tx| s.open_password_form(PasswordStep::Change)).build(k).key("settings/change-password");
    let remove = small("Remove password\u{2026}").on_press(|s: &mut App, _: &mut Tx| s.open_password_form(PasswordStep::Remove)).build(k).key("settings/remove-password");
    let lock = small("Lock now").icon(&crate::ui::icons::LOCK).on_press(|s: &mut App, _: &mut Tx| s.lock_now()).build(k).key("settings/lock-now");
    let mut c = col()
        .gap(8.0)
        .child(text(again).font(k.ty.ui).color(k.c.text_base).wrap().key("settings/password-state"))
        .child(row().gap(8.0).flex_wrap().child(change).child(remove).child(lock));
    if sec.can_touch_id {
        let on = sec.touch_id;
        c = c.child(
            Checkbox::new(on)
                .label("Unlock with Touch ID on this Mac")
                .description("When the time is up a fingerprint opens the book. The password is still needed on another Mac, from a backup, or after Lock now.")
                .on_toggle(move |s: &mut App| s.set_touch_id(!on))
                .build(k)
                .key("settings/touch-id"),
        );
    }
    c.child(text(NO_RECOVERY).font(k.ty.small).color(k.c.text_muted).wrap())
}

/// The "Prices" line of "This book": the app's only network access, said plainly, with its
/// off switch.
pub fn prices(s: &App, k: &Kit) -> El {
    let agreed: Vec<&str> = Service::ALL.into_iter().filter(|x| s.data.agreed_to(*x)).map(Service::label).collect();
    let said = format!(
        "Money goes to the internet only when you press Refresh prices on Net worth. It sends the ticker symbols of this book's holdings (and metals' futures symbols) to Yahoo Finance ({}), and its coins' ids with the book's currency code to CoinGecko ({}). Nothing else: no amounts, no quantities, no names.",
        crate::prices::source::YAHOO_HOSTS.join(" or "),
        crate::prices::source::COINGECKO_HOST
    );
    // An off switch only: agreeing happens in the dialog Refresh prices shows, which says
    // exactly what would be sent and asks the book's currency.
    let allow = if agreed.is_empty() {
        text("Not allowed for this book yet. Refresh prices asks first, naming each service and what it would be sent.")
            .font(k.ty.ui)
            .color(k.c.text_base)
            .wrap()
            .key("settings/price-consent-off")
    } else {
        Checkbox::new(true)
            .label("Allow Refresh prices for this book")
            .description(format!("Allowed for {}. Untick to be asked again before anything is sent.", agreed.join(" and ")))
            .on_toggle(|s: &mut App| {
                s.edit(|d| d.withdraw_price_consent());
            })
            .build(k)
            .key("settings/price-consent")
    };
    col().gap(8.0).child(text(said).font(k.ty.ui).color(k.c.text_muted).wrap()).child(allow)
}

/// "This Mac": how long a book stays unlocked. Kept with this Mac's preferences, not in any
/// book (a book copied to another Mac doesn't carry its lock time along).
pub fn this_mac(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
    let labels: Vec<&str> = LockAfter::ALL.iter().map(|x| x.label()).collect();
    let pick = Select::new("settings/lock-after", &labels)
        .label("Ask for a book's password again")
        .width(230.0)
        .current(Some(s.books.lock_after.label()))
        .open_state(&s.settings.lock_menu, |s: &mut App| &mut s.settings.lock_menu)
        .on_choose(|s: &mut App, label: &str, _: &mut Tx| {
            if let Some(x) = LockAfter::ALL.into_iter().find(|x| x.label() == label) {
                s.set_lock_after(x);
            }
        })
        .build(k, layer)
        .key("settings/lock-after-trigger");
    let about = "For books with a password, counted for each book from when it was unlocked, and kept through quitting the app. A shorter time applies at once; a longer one from the next unlock. Money doesn't lock a book when the Mac sleeps: the Mac's own lock covers that.";
    card(k)
        .key("settings/mac")
        .px(24.0)
        .pt(18.0)
        .pb(16.0)
        .gap(10.0)
        .child(super::heading(k, "This Mac"))
        .child(row().gap(12.0).items_center().flex_wrap().child(text("Ask for a book's password again").font(k.ty.ui).color(k.c.text_base)).child(pick))
        .child(text(about).font(k.ty.small).color(k.c.text_muted).wrap())
}
