//! The update dialog (one, which follows the phase), the release notes it shares with the
//! card, the line under the toolbar, and the cover while an update is being installed.

use rune::{El, Key, KeyEvent, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, Dialog as KitDialog, IconButton, IconButtonVariant, Kit, Progress};

use super::{Card, Dialog, Strip, Unfinished, source, words};
use crate::app::App;
use crate::model::release::{Changes, Notes};
use crate::model::updates::{Action, Failure, Last, Phase};
use crate::ui::{buttons, graphics, icons, theme};

/// What each release after the installed one changed, newest first, in a region that scrolls
/// past `max_h`. `None` when there is nothing to say.
pub fn notes(k: &Kit, notes: &Notes, max_h: f32) -> Option<El> {
    if notes.releases.is_empty() {
        return None;
    }
    let sections = notes.releases.iter().enumerate().map(|(i, r)| release(k, r, i == 0, i + 1 == notes.releases.len()));
    let list = col().w_full().gap(15.0).px(2.0).pt(13.0).pb(3.0).children(sections);
    let viewport = col()
        .key("updates/notes")
        .w_full()
        .max_h(max_h)
        .min_h(0.0)
        .shrink()
        .scroll(rune::ScrollSpec::default())
        .child(list)
        .role("region")
        .label("Update release notes")
        .focusable(true)
        .on_key_preview(|s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
            // In the card, back to its button. In a dialog, and from a link, Shift-Tab is as usual.
            let back = s.updates.dialog.is_none() && ev.key == Key::Tab && ev.mods.shift && tx.focused() == Some("updates/notes");
            if back {
                tx.focus("updates/button", true);
            }
            back
        });
    Some(col().w_full().min_h(0.0).shrink().border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak).child(k.scroll_bar(k.focus_ring(viewport, 2.0, 0.0))))
}

fn release(k: &Kit, changes: &Changes, newest: bool, last: bool) -> El {
    let version = changes.version;
    let title = if newest { "What\u{2019}s changed".to_owned() } else { format!("Changes in {version}") };
    let bullets = changes.bullets.iter().map(|words| {
        row().w_full().gap(9.0).items_start().role("listitem")
            .child(el().size(3.5, 3.5).radius(1.75).fill(k.c.text_muted).mt(8.0).ml(7.0).a11y_hidden())
            .child(text(words.clone()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
    });
    let page = source::release_page(version);
    let link = row()
        .key(format!("updates/release-{version}"))
        .gap(4.0)
        .items_center()
        .role("link")
        .label(format!("View release {version} on GitHub"))
        .cursor(rune::Cursor::Pointer)
        .focusable(true)
        .press_on_return()
        .radius(5.0)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            if let Err(e) = tx.open_url(&page) {
                s.log.line("updates", format!("the release's page couldn't be opened ({e:?})"));
            }
        })
        .child(text("View release on GitHub").font(theme::body(12.5, 510.0, 18.0)).color(k.c.text_accent))
        .child(icon(&icons::EXTERNAL, 13.0).color(k.c.text_accent));
    // In the card, Tab past the last link closes it and leaves the focus on its button.
    let link = link.on_key_preview(move |s: &mut App, ev: &KeyEvent, tx: &mut Tx| {
        let leave = last && ev.key == Key::Tab && !ev.mods.shift && s.updates.dialog.is_none();
        if leave {
            s.updates.card = Card::Returning;
            tx.focus("updates/button", true);
        }
        leave
    });
    col()
        .w_full()
        .gap(7.0)
        .child(text(title).font(k.ty.ui_medium).color(k.c.text_base).role("heading"))
        .child(col().w_full().gap(5.0).role("list").children(bullets))
        .child(row().child(k.focus_ring(link, 2.0, 1.0)))
}

/// What a dialog says and offers. No `confirm`: one button to dismiss it.
struct Sheet {
    title: String,
    words: String,
    icon: bool,
    body: Option<El>,
    width: f32,
    cancel: &'static str,
    confirm: Option<&'static str>,
}

fn sheet(s: &App, k: &Kit, max_h: f32) -> Option<Sheet> {
    let installed = s.updates.installed;
    let using = format!("You\u{2019}re using Money {installed}.");
    let plain = |title: String, words: String, cancel, confirm| Sheet { title, words, icon: false, body: None, width: 452.0, cancel, confirm };
    if let Some(Dialog::Unfinished(what)) = s.updates.dialog {
        // "Quit Money" asks too, and isn't a restart.
        let doing = if s.updates.phase.action() == Some(Action::Explain) { "quitting" } else { "restarting" };
        let (first, back) = match what {
            Unfinished::Bill => ("Finish or cancel the open bill", "Return to bill"),
            Unfinished::Edit => ("Finish or cancel the open edit", "Return to edit"),
            Unfinished::FirstBook => ("Create your book, or clear what you typed,", "Return to book"),
            Unfinished::Password => ("Unlock the book, or clear the password,", "Return to password"),
        };
        let words = format!("{first} before {doing} Money.");
        return Some(plain("Finish your edit first".into(), words, back, None));
    }
    s.updates.dialog?;
    let notes = |o: &crate::model::release::Offer| notes(k, &o.notes, max_h);
    Some(match &s.updates.phase {
        Phase::Idle(Last::Current) => Sheet { icon: true, ..plain("Money is up to date".into(), format!("Money {installed} is the latest version."), "OK", None) },
        Phase::Checking { .. } | Phase::Idle(_) => Sheet { icon: true, width: 380.0, ..plain("Checking for updates\u{2026}".into(), using, "Close", None) },
        Phase::Available(o) => Sheet {
            icon: true,
            body: notes(o),
            width: 496.0,
            ..plain(format!("Money {} is available", o.version), format!("{using} The download is {}.", o.size_words()), "Later", Some("Download"))
        },
        phase @ (Phase::Downloading { offer, .. } | Phase::Verifying(offer)) => {
            let title = match phase {
                Phase::Verifying(_) => format!("Verifying Money {}\u{2026}", offer.version),
                _ => format!("Downloading Money {}", offer.version),
            };
            let share = if matches!(phase, Phase::Verifying(_)) { 1.0 } else { phase.percent() as f32 / 100.0 };
            let bar = Progress::new(Some(share)).color(theme::blue(k)).track_color(theme::group(k)).build(k).w_full().label("Download");
            Sheet { icon: true, body: Some(bar), ..plain(title, words::detail(phase), "Close", None) }
        }
        Phase::Ready(o) => Sheet {
            icon: true,
            body: notes(o),
            width: 512.0,
            ..plain(format!("Install update {} and restart Money?", o.version), restart_words(s).into(), "Later", Some("Restart and install"))
        },
        // A copy that is ready and couldn't be put in place asks again before the next try.
        Phase::Failed(f) => {
            let (title, words) = words::failure(f, installed);
            let cancel = if matches!(f, Failure::WrongPlace(_) | Failure::Replaced(_)) { "Stay open" } else { "Cancel" };
            plain(title.into(), words, cancel, Some(words::retry(f)))
        }
        Phase::Installing(_) => return None,
    })
}

/// What restarting means for what is on screen.
fn restart_words(s: &App) -> &'static str {
    if s.book.is_none() {
        "Money will quit and reopen. You\u{2019}ll return to this screen."
    } else if s.is_locked() {
        "Money will quit and reopen. This book will stay locked."
    } else if s.read_only() {
        "Money will quit and reopen. This book won\u{2019}t be changed."
    } else {
        "Money will save your changes, quit and reopen. Finish or cancel any open edits first."
    }
}

/// Mounts the update dialog, over whatever else is open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>, window_h: f32) {
    let Some(sheet) = sheet(s, k, (window_h - 270.0).max(110.0)) else { return };
    let close = |s: &mut App, _: &mut Tx| s.close_update_dialog();
    let head = row()
        .w_full()
        .gap(11.0)
        .items_center()
        .children(sheet.icon.then(|| graphics::app_icon(36.0)))
        .child(text(sheet.title.clone()).font(theme::body(18.0, 640.0, 24.0)).color(k.c.text_base).role("heading").wrap().grow(1.0).w(0.0));
    let body = col()
        .w_full()
        .gap(14.0)
        .child(col().w_full().gap(7.0).child(head).child(text(sheet.words).font(k.ty.ui).color(k.c.text_muted).wrap().key("updates/dialog/words")))
        .children(sheet.body);
    let only = sheet.confirm.is_none();
    let cancel = Button::new(sheet.cancel).variant(if only && sheet.cancel != "Close" { ButtonVariant::Contrast } else { ButtonVariant::Neutral }).on_press(close).build(k).key("updates/dialog/cancel");
    let mut footer = row().gap(8.0);
    if let Some(label) = sheet.confirm {
        let confirm = Button::new(label).variant(ButtonVariant::Contrast).on_press(|s: &mut App, tx: &mut Tx| s.confirm_update_dialog(tx)).build(k);
        footer = footer.child(cancel).child(confirm.default_button().autofocus().key("updates/dialog/confirm"));
    } else {
        footer = footer.child(cancel.default_button().autofocus());
    }
    KitDialog::new("updates/dialog", sheet.title)
        .open(true)
        .width(sheet.width)
        .fit()
        .header(false)
        .close_button(false)
        .body_padded(true)
        .child(body)
        .footer(footer)
        .on_close_tx(close)
        .build(k, layer);
}

/// "Money 0.2.0 downloaded." and the like, under the toolbar. Not over a book's own notice,
/// nor on a lock screen.
pub fn strip(s: &App, k: &Kit) -> Option<El> {
    let strip = s.updates.strip.filter(|_| s.notice.is_none() && !s.is_locked())?;
    let (words, act) = match (strip, &s.updates.phase) {
        (Strip::Updated, _) => (format!("Money was updated to {}.", s.updates.installed), None),
        (Strip::Downloaded, Phase::Ready(o)) => (format!("Money {} downloaded.", o.version), Some("Review update")),
        (Strip::Failed, Phase::Failed(f)) => (format!("{}.", words::failure(f, s.updates.installed).0), Some("Show details")),
        _ => return None,
    };
    let failed = strip == Strip::Failed;
    let (mark, ink) = if failed { (&icons::WARNING, k.c.warning.fg) } else { (&icons::OK_CIRCLE, k.c.success.fg) };
    let line = row().key("updates/strip").w_full().max_w(crate::ui::layout::CONTENT_MAX).gap(10.0).px(16.0).py(8.0).items_center().radius(k.radius.md);
    let line = if failed { line.fill(k.c.warning.bg).border(1.0, k.c.warning.border).role("alert") } else { line.fill(theme::tint(k)).role("status") };
    let line = line
        .child(icon(mark, 17.0).color(ink))
        .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
        .children(act.map(|label| {
            buttons::section_action(label)
                .on_press(|s: &mut App, _: &mut Tx| {
                    s.updates.strip = None;
                    s.open_update_dialog(Dialog::Status);
                })
                .build(k)
                .key("updates/strip/act")
        }))
        .child(
            IconButton::new(k.glyph.close)
                .variant(IconButtonVariant::GhostMuted)
                .label("Dismiss")
                .on_press(|s: &mut App, _: &mut Tx| s.updates.strip = None)
                .build(k)
                .key("updates/strip/dismiss"),
        );
    Some(col().w_full().items_center().px(theme::PAGE_PAD).pt(4.0).pb(10.0).child(line))
}

/// The whole window while the installer is started: no balances, nothing to press.
pub fn installing(s: &App, k: &Kit) -> El {
    let version = s.updates.phase.offer().map(|o| o.version.to_string()).unwrap_or_default();
    col()
        .key("updates/installing")
        .w_full()
        .h_full()
        .center()
        .gap(14.0)
        .fill(k.c.bg_base)
        .role("status")
        .child(graphics::app_icon(54.0))
        .child(text(format!("Installing Money {version}\u{2026}")).font(theme::body(17.0, 640.0, 22.0)).color(k.c.text_base).role("heading"))
        .child(text("Money will reopen when the update is installed.").font(k.ty.ui).color(k.c.text_muted))
}
