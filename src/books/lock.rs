//! A book with a password, in the app: the lock screen a locked book shows in place of its
//! screens, the dialogs that set, change and remove a password, the one-time Touch ID offer,
//! and what the app does with the store's answers. The cryptography is `crypt.rs`, the
//! Keychain `vault.rs`, the specification `ENCRYPTION.md`.
//!
//! While a book is locked the app holds none of it: `App::data` is an empty document with the
//! book's colour and icon, nothing is saved, and menu commands wait. Unlocking is by the
//! password, or by a fingerprint where Touch ID was turned on for the book on this Mac.
//!
//! Keys: `books/lock` (the screen), `books/lock/name`, `…/password`, `…/unlock`, `…/touch-id`;
//! `books/password` (the dialog: `/current`, `/new`, `/again`), `books/touch-id-offer`.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

use super::Busy;
use super::crypt::Secret;
use super::vault::{LockAfter, Security};
use crate::app::App;
use crate::model::{BookColor, BookIcon, Data};
use crate::store::Job;
use crate::ui::book::book_tile;
use crate::ui::{ConfirmDialog, FormDialog, PasswordDraft, PasswordInput, Screen, TopBar, icons, username};

/// How long after the store refused to lock a book the timer asks again, in seconds.
pub const LOCK_RETRY: u64 = 60;

/// What every place that sets or asks for a password says.
pub const NO_RECOVERY: &str = "A forgotten password cannot be recovered: there is no reset, and nobody can open the book without it.";

/// The book on screen is locked.
#[derive(Clone, Debug, Default)]
pub struct Locked {
    pub name: String,
    pub color: BookColor,
    pub icon: BookIcon,
    pub password: PasswordDraft,
    /// A fingerprint opens it on this Mac.
    pub touch_id: bool,
    /// Why the last try with Touch ID didn't open it.
    pub touch_id_note: Option<String>,
    /// The lock screen the app started on, before the store has said whether a fingerprint
    /// opens the book: if one does, it is asked for without a press, once.
    pub at_launch: bool,
}

/// What the password dialog is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordStep {
    Set,
    Change,
    Remove,
}

/// The set / change / remove password dialog.
#[derive(Clone, Debug)]
pub struct PasswordForm {
    pub step: PasswordStep,
    pub current: PasswordDraft,
    pub new: PasswordDraft,
    pub again: PasswordDraft,
    pub error: Option<String>,
}

impl PasswordForm {
    pub fn new(step: PasswordStep) -> PasswordForm {
        PasswordForm { step, current: PasswordDraft::default(), new: PasswordDraft::default(), again: PasswordDraft::default(), error: None }
    }
}

/// Checks a new password typed twice; the reason goes under the field it concerns.
pub fn check_new(new: &mut PasswordDraft, again: &mut PasswordDraft) -> Option<Secret> {
    if new.is_empty() {
        new.error = Some("Enter a password.".into());
        return None;
    }
    if new.text() != again.text() {
        again.error = Some("The two passwords are not the same.".into());
        return None;
    }
    Some(Secret::new(new.text()))
}

/// Seconds since 1970 as a time of day, with the date when it isn't today: "9:14 PM",
/// "Nov 21, 9:14 PM".
pub fn clock_words(at: u64, now: u64) -> String {
    use chrono::{Local, TimeZone};
    let (Some(when), Some(today)) = (Local.timestamp_opt(at as i64, 0).single(), Local.timestamp_opt(now as i64, 0).single()) else {
        return "later".into();
    };
    let time = when.format("%-I:%M %p").to_string();
    if when.date_naive() == today.date_naive() { time } else { format!("{}, {time}", when.format("%b %-d")) }
}

impl App {
    /// Whether the book on screen is locked.
    pub fn is_locked(&self) -> bool {
        self.books.locked.is_some()
    }

    /// The open book's lock, if it has a password.
    pub fn security(&self) -> Option<&Security> {
        self.books.security.as_ref()
    }

    /// The time, as the Keychain's clock has it (tests move it).
    pub fn vault_now(&self) -> u64 {
        match &self.store {
            Some(store) => store.vault().now(),
            None => 1_800_000_000,
        }
    }

    /// Shows `name` locked: nothing of it is in memory.
    pub fn show_locked(&mut self, name: String, color: BookColor, icon: BookIcon, touch_id: bool) {
        let mut empty = Data::default();
        empty.settings.color = color;
        empty.settings.icon = icon;
        let keep = self.books.locked.take().filter(|l| l.name == name);
        // An import preview left open goes: it may show what an encrypted file holds and
        // carries the password typed for it, and nothing of that stays above a lock screen.
        self.books.import = None;
        self.open_book(name.clone(), empty);
        self.books.security = None;
        // The password field has the focus as the lock screen appears: type and press Return.
        let mut password = PasswordDraft::default();
        password.edit.focused = true;
        self.books.locked = Some(Locked { name, color, icon, touch_id, touch_id_note: keep.and_then(|l| l.touch_id_note), password, at_launch: false });
    }

    /// Tries the typed password.
    pub fn submit_unlock(&mut self) {
        if self.books_busy() {
            return;
        }
        let Some(l) = &mut self.books.locked else { return };
        if l.password.is_empty() {
            l.password.error = Some("Enter this book's password.".into());
            return;
        }
        let (name, password) = (l.name.clone(), Secret::new(l.password.text()));
        self.send_locked(Job::Unlock { name: name.clone(), password }, Busy::Opening(name));
    }

    /// Asks for a fingerprint.
    pub fn unlock_with_touch_id(&mut self) {
        if self.books_busy() {
            return;
        }
        let Some(l) = &mut self.books.locked else { return };
        l.touch_id_note = None;
        let name = l.name.clone();
        self.send_locked(Job::UnlockWithTouchId { name: name.clone() }, Busy::Opening(name));
    }

    /// A job about a locked book: there is nothing to save first.
    fn send_locked(&mut self, job: Job, busy: Busy) {
        if let Some(store) = &self.store {
            store.run(job);
            self.books.busy = Some(busy);
        }
    }

    /// "Lock now": saves, forgets the book's key and its unlock window on this Mac, and shows
    /// the lock screen. The password opens it again, or a fingerprint where Touch ID is on
    /// for the book (Touch ID is turned off only in Settings).
    pub fn lock_now(&mut self) {
        self.books.switcher_open = false;
        self.lock_book();
    }

    /// Asks the store to lock the open book; whether it was asked.
    fn lock_book(&mut self) -> bool {
        if self.book.is_none() || self.books.security.is_none() || self.is_locked() || self.books_busy() {
            return false;
        }
        self.books.lock_refused = None;
        let name = self.book_name().to_owned();
        self.send_job(Job::Lock { name: name.clone() }, Busy::Opening(name))
    }

    /// The set time is up: the open book asks again (a fingerprint still works).
    pub fn lock_if_time_is_up(&mut self) -> bool {
        let Some(at) = self.books.security.as_ref().and_then(|s| s.locks_at(self.books.lock_after)) else { return false };
        if self.is_locked() || self.books_busy() || self.vault_now() < at {
            return false;
        }
        // The store refused (the book's changes couldn't be saved, or its file is away): it
        // isn't asked again every frame, only once something more has been written, or a
        // minute on (the save that put a moved-away file back wakes nothing).
        if let (Some((at_writes, retry_at)), Some(store)) = (self.books.lock_refused, &self.store)
            && store.writes() == at_writes
            && self.vault_now() < retry_at
        {
            return false;
        }
        self.lock_book()
    }

    /// The store refused to lock the open book: it stays open with `why`, and the timer
    /// asks again a minute on (waking the window for it) or once a save has been written.
    pub fn lock_was_refused(&mut self, why: String, writes: u64) {
        self.books.busy = None;
        self.books.lock_refused = Some((writes, self.vault_now() + LOCK_RETRY));
        self.notice = Some(why);
        self.wake_in(LOCK_RETRY + 1);
    }

    /// Wakes the window in `secs` seconds. Only the real app has a clock running.
    fn wake_in(&self, secs: u64) {
        if !self.remember_view {
            return;
        }
        let Some(waker) = self.waker() else { return };
        std::thread::Builder::new()
            .name("money-lock-timer".into())
            .spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(secs));
                waker();
            })
            .ok();
    }

    /// Wakes the window when the open book's time is up, so it locks without waiting for a
    /// click. Only the real app has a clock running: in scenes and tests the time it would be
    /// set for is recorded and nothing waits.
    pub fn arm_lock_timer(&mut self) {
        let at = self.books.security.as_ref().and_then(|s| s.locks_at(self.books.lock_after));
        self.books.lock_wake = at;
        if !self.remember_view {
            return;
        }
        let Some(at) = at else { return };
        self.wake_in(at.saturating_sub(self.vault_now()) + 1);
    }

    /// Changes how long books stay unlocked on this Mac.
    pub fn set_lock_after(&mut self, policy: LockAfter) {
        self.books.lock_after = policy;
        if let Some(store) = &self.store {
            store.vault().set_policy(policy);
            // The books left in the background lock by this setting now, not at the next
            // listing: made longer again a moment later, they have still locked.
            store.run(Job::Expire { policy });
        }
        // A shorter time takes effect now: the wake-up set for the old one would come late.
        self.arm_lock_timer();
        // And is remembered now: a shorter time lost to a crash would let the old, longer
        // window open the book at the next launch.
        self.remember_view_now();
    }

    pub fn open_password_form(&mut self, step: PasswordStep) {
        if !self.is_locked() && self.book.is_some() {
            self.books.password_form = Some(PasswordForm::new(step));
        }
    }

    /// Validates the password dialog and sends the change.
    pub fn submit_password_form(&mut self) {
        if self.books_busy() {
            return;
        }
        let Some(f) = &mut self.books.password_form else { return };
        f.error = None;
        let current = match f.step {
            PasswordStep::Set => None,
            _ if f.current.is_empty() => {
                f.current.error = Some("Enter the current password.".into());
                return;
            }
            _ => Some(Secret::new(f.current.text())),
        };
        let new = match f.step {
            PasswordStep::Remove => None,
            _ => match check_new(&mut f.new, &mut f.again) {
                Some(p) => Some(p),
                None => return,
            },
        };
        let name = self.book_name().to_owned();
        let data = Box::new(self.data.clone());
        if !self.send_job(Job::SetPassword { name: name.clone(), data, current, new }, Busy::Securing(name))
            && let Some(f) = &mut self.books.password_form
        {
            f.error = Some("Changes aren't being saved in this session, so there's no file to encrypt.".into());
        }
    }

    /// Turns Touch ID on or off for the open book on this Mac (Settings' switch, and "Use
    /// Touch ID" in the offer). Turning it on asks for a fingerprint first, on the store's
    /// thread; why it wasn't turned on, if it wasn't, comes back in the notice.
    pub fn set_touch_id(&mut self, on: bool) {
        if self.books_busy() || self.is_locked() || self.books.security.is_none() {
            return;
        }
        // The switch was used: the question the offer asks has been answered for this book,
        // so the offer is never made after it (turning it off must not bring "Use Touch ID?").
        if let Some(id) = self.books.security.as_ref().map(|s| s.id.clone()) {
            self.touch_id_was_offered(&id);
        }
        let name = self.book_name().to_owned();
        if let Some(store) = &self.store {
            store.run(Job::TouchId { name: name.clone(), on });
            self.books.busy = Some(Busy::TouchId(name));
        }
    }

    /// Answers "Use Touch ID to unlock this book on this Mac?".
    pub fn answer_touch_id_offer(&mut self, yes: bool) {
        if self.books.touch_id_offer.take().is_some() && yes {
            self.set_touch_id(true);
        }
    }

    /// Remembers that the Touch ID offer has been made for the book with the salt `id`, now
    /// and not at quit: it must not come back after a crash either.
    fn touch_id_was_offered(&mut self, id: &str) {
        if !self.books.touch_id_asked.iter().any(|asked| asked == id) {
            self.books.touch_id_asked.push(id.to_owned());
            self.remember_view_now();
        }
    }

    /// The store's word on the open book's lock.
    pub fn book_secured(&mut self, name: &str, security: Option<Security>) {
        if self.book.as_deref() != Some(name) || self.is_locked() {
            return;
        }
        // The same book under a new key (its password was changed): what was settled about
        // Touch ID for the old key is settled for the new one, so the offer isn't made twice.
        if let (Some(old), Some(new)) = (&self.books.security, &security)
            && old.id != new.id
            && self.books.touch_id_asked.contains(&old.id)
        {
            let id = new.id.clone();
            self.touch_id_was_offered(&id);
        }
        // A book that has Touch ID on has had the question answered, however it was turned on.
        if let Some(id) = security.as_ref().filter(|s| s.touch_id).map(|s| s.id.clone()) {
            self.touch_id_was_offered(&id);
        }
        // Straight after a password opened it, once per book per Mac, whatever is answered
        // and whether or not turning it on then works: offer Touch ID. Never again after
        // that, "Lock now" included; Settings has the switch.
        if let Some(s) = &security
            && s.can_touch_id
            && !s.touch_id
            && !self.books.touch_id_asked.contains(&s.id)
            && self.books.password_form.is_none()
        {
            let id = s.id.clone();
            self.books.touch_id_offer = Some(id.clone());
            self.touch_id_was_offered(&id);
        }
        // A new window (unlocked again, a new password): an earlier refusal to lock is over.
        if security.as_ref().map(|s| (&s.id, s.unlocked_at)) != self.books.security.as_ref().map(|s| (&s.id, s.unlocked_at)) {
            self.books.lock_refused = None;
        }
        self.books.security = security;
        self.arm_lock_timer();
    }
}

/// The lock screen: the book's tile, name and "Locked"; its name as the username a password
/// manager files the password under; the password; Unlock (Return); a fingerprint where one
/// is set up; and that a forgotten password is gone for good.
pub fn screen(s: &App, k: &Kit, l: &Locked) -> Screen {
    let busy = s.books_busy();
    let password = PasswordInput::new(&l.password, "Password")
        .key("books/lock/password")
        .autofocus()
        .build(k, |s: &mut App| &mut s.books.locked.get_or_insert_with(Locked::default).password);
    let unlock = Button::new(if busy { "Unlocking\u{2026}" } else { "Unlock" })
        .variant(ButtonVariant::Contrast)
        .disabled(busy)
        .on_press(|s: &mut App, _: &mut Tx| s.submit_unlock())
        .build(k)
        .default_button()
        .key("books/lock/unlock");
    let mut actions = row().w_full().gap(8.0).justify_end().items_center();
    if l.touch_id {
        actions = actions.child(
            Button::new("Unlock with Touch ID")
                .variant(ButtonVariant::Neutral)
                .disabled(busy)
                .on_press(|s: &mut App, _: &mut Tx| s.unlock_with_touch_id())
                .build(k)
                .key("books/lock/touch-id"),
        );
    }
    actions = actions.child(unlock);
    let head = row()
        .gap(12.0)
        .items_center()
        .child(book_tile(k, l.color, l.icon, 40.0))
        .child(
            col()
                .gap(2.0)
                .child(text(l.name.clone()).font(crate::ui::theme::WELCOME_TITLE).color(k.c.text_base).role("heading").single_line().truncate())
                .child(
                    row()
                        .gap(5.0)
                        .items_center()
                        .child(icon(&icons::LOCK, 14.0).color(k.c.text_muted))
                        .child(text("Locked").font(k.ty.ui).color(k.c.text_muted)),
                ),
        );
    let mut panel = col()
        .key("books/lock")
        .w_full()
        .max_w(420.0)
        .gap(16.0)
        .child(head)
        .child(text("This book is encrypted. Enter its password to open it.").font(k.ty.ui).color(k.c.text_muted).wrap())
        .child(username(k, &l.name, "books/lock/name"))
        .child(password);
    if let Some(note) = &l.touch_id_note {
        panel = panel.child(text(note.clone()).font(k.ty.ui).color(k.c.text_muted).wrap().key("books/lock/touch-id-note").role("status"));
    }
    panel = panel.child(actions).child(text(NO_RECOVERY).font(k.ty.small).color(k.c.text_muted).wrap());
    let body = col().w_full().h_full().items_center().px(crate::ui::theme::PAGE_PAD).pt(56.0).child(panel);
    TopBar::new(l.name.clone()).subtitle("Locked").over(body)
}

/// Mounts the password dialog and the Touch ID offer while they're open.
pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.books.password_form {
        password_dialog(s, k, layer, f);
    }
    if s.books.touch_id_offer.is_some() && s.books.password_form.is_none() {
        ConfirmDialog::new(
            "books/touch-id-offer",
            format!("Use Touch ID to unlock \u{201c}{}\u{201d} on this Mac?", s.book_name()),
            "When the book asks again, a fingerprint will open it instead of the password. The password still opens it, and is what you need on another Mac or from a backup. Money asks this once; Touch ID can be turned on or off later in Settings.",
        )
        .open(true)
        .width(440.0)
        .plain()
        .cancel_label("Not now")
        .confirm("Use Touch ID", |s: &mut App, _: &mut Tx| s.answer_touch_id_offer(true))
        .on_cancel(|s: &mut App, _: &mut Tx| s.answer_touch_id_offer(false))
        .build(k, layer);
    }
}

fn form(s: &mut App) -> &mut PasswordForm {
    s.books.password_form.get_or_insert_with(|| PasswordForm::new(PasswordStep::Set))
}

fn password_dialog(s: &App, k: &Kit, layer: &mut Vec<El>, f: &PasswordForm) {
    let name = s.book_name();
    let busy = matches!(s.books.busy, Some(Busy::Securing(_)));
    let (title, about, label) = match f.step {
        PasswordStep::Set => (
            format!("Set a password for \u{201c}{name}\u{201d}"),
            "The book's file is encrypted with it from now on, and Money asks for it to open the book.".to_owned(),
            "Set password",
        ),
        PasswordStep::Change => (
            format!("Change the password of \u{201c}{name}\u{201d}"),
            "Copies of this book made earlier (exports, backups) still open with the old password.".to_owned(),
            "Change password",
        ),
        PasswordStep::Remove => (
            format!("Remove the password of \u{201c}{name}\u{201d}?"),
            "The book's file will no longer be encrypted: anyone who can read the file can read the book. Copies made earlier keep their password.".to_owned(),
            "Remove password",
        ),
    };
    let mut d = FormDialog::new("books/password", title).open(true).width(440.0).description(about).field(username(k, name, "books/password/name"));
    if f.step != PasswordStep::Set {
        d = d.field(PasswordInput::new(&f.current, "Current password").key("books/password/current").build(k, |s: &mut App| &mut form(s).current));
    }
    if f.step != PasswordStep::Remove {
        d = d
            .field(PasswordInput::new(&f.new, "New password").new_password().key("books/password/new").build(k, |s: &mut App| &mut form(s).new))
            .field(PasswordInput::new(&f.again, "The same again").new_password().key("books/password/again").build(k, |s: &mut App| &mut form(s).again))
            .field(text(NO_RECOVERY).font(k.ty.ui).color(k.c.warning.fg).wrap().key("books/password/warning"));
    }
    d.error(f.error.clone())
        .submit_enabled(!busy)
        .submit(if busy { "Working\u{2026}" } else { label }, |s: &mut App, _: &mut Tx| s.submit_password_form())
        .on_cancel(|s: &mut App, _: &mut Tx| {
            if !matches!(s.books.busy, Some(Busy::Securing(_))) {
                s.books.password_form = None;
            }
        })
        .build(k, layer);
}
