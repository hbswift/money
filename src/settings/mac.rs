//! Settings › This Mac: what is this Mac's and no book's (kept with the view choices in
//! `view_prefs`, never in a book's file): the appearance, the text size, how long books with
//! a password stay unlocked, the version (and updating it), and the log file.
//!
//! Keys: `settings/mac` (the card); `settings/version` (`/detail`, `/button`: `updates`); `settings/appearance` (the three segments);
//! `settings/text-size` (the slider); `settings/lock-after` (its trigger
//! `settings/lock-after-trigger`) with `settings/lock-info`; `settings/log` (the line) with
//! `settings/log/reveal` and `settings/log/copy`.

use rune::{El, Tx, col, row, text};
use rune_kit::{Kit, SegmentedControl, Select, Slider};

use super::{info, line, small};
use crate::instant::PickNow;
use crate::app::App;
use crate::books::new_book::shorten_home;
use crate::books::vault::LockAfter;
use crate::ui::theme::{self, Appearance, TextSize};
use crate::ui::{card, icons};
use crate::updates::{From, words};

impl App {
    /// This Mac's appearance. The app's own drawing follows at once (the next frame's kit);
    /// the window's chrome (its title bar buttons, native menus and sheets) is told too.
    pub fn set_appearance(&mut self, appearance: Appearance, tx: &mut Tx) {
        if self.appearance == appearance {
            return;
        }
        self.appearance = appearance;
        tx.set_color_scheme(appearance.scheme());
        self.log.line("app", format!("appearance set to {}", appearance.id()));
        self.remember_view_now();
    }

    /// This Mac's text size: the whole view's zoom, at once. The smallest window grows with
    /// it, so no screen is left with less room than it was laid out for.
    pub fn set_text_size(&mut self, size: TextSize, tx: &mut Tx) {
        if self.text_size == size {
            return;
        }
        self.text_size = size;
        let min = size.min_window(crate::shell::MIN_WINDOW_SIZE);
        tx.set_window_size_limits(Some(min), None);
        // A window smaller than the new smallest size is brought up to it (not one that is
        // zoomed to fill the screen: the system sizes that).
        if let Some(p) = self.placement.as_ref().filter(|p| !p.maximized && !p.full_screen) {
            let (w, h) = p.logical_content_size();
            if w < min.0 || h < min.1 {
                tx.resize_window((w.max(min.0), h.max(min.1)));
            }
        }
        self.log.line("app", format!("text size set to {}", size.id()));
        self.remember_view_now();
    }

    /// "Copy log": the newest lines (what the log keeps in memory: no file is read here) go
    /// to the clipboard, ready to paste into a message.
    pub fn copy_log(&mut self, tx: &mut Tx) {
        let lines = self.log.recent();
        self.settings.log_copied = Some(lines.len());
        // Nothing logged: the clipboard keeps what it had (the line under the button says so).
        if !lines.is_empty() {
            tx.copy(lines.join("\n") + "\n");
        }
    }
}

/// The version running, how an update of it stands and the one button for it.
fn version(s: &App, k: &Kit) -> El {
    let phase = &s.updates.phase;
    let button = small(words::button(phase))
        .help(words::help(phase, s.updates.installed))
        .disabled(phase.busy())
        .on_press(|s: &mut App, tx: &mut Tx| s.press_update(From::Settings, tx))
        .build(k)
        .key("settings/version/button");
    row()
        .w_full()
        .gap(16.0)
        .items_center()
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .gap(2.0)
                .child(text(format!("Money {}", s.updates.installed)).font(k.ty.ui_medium).color(k.c.text_base))
                .child(text(words::detail(phase)).font(k.ty.small).color(k.c.text_muted).wrap().key("settings/version/detail")),
        )
        .child(button)
}

fn appearance(s: &App, k: &Kit) -> El {
    let labels: Vec<&str> = Appearance::ALL.iter().map(|a| a.label()).collect();
    let chosen = Appearance::ALL.iter().position(|a| *a == s.appearance);
    let control = SegmentedControl::new(&labels, chosen)
        .label("Appearance")
        .on_pick_now(|s: &mut App, i: usize, tx: &mut Tx| {
            if let Some(a) = Appearance::ALL.get(i) {
                s.set_appearance(*a, tx);
            }
        })
        .build(k)
        .key("settings/appearance");
    // In a row of its own, so the line doesn't stretch it (its thumb wouldn't follow).
    row().child(control)
}

fn text_size(s: &App, k: &Kit) -> El {
    // While the knob is dragged it follows the pointer and nothing else moves; the size is
    // applied when it is let go (or at once from the keyboard), so the page doesn't change
    // size under the pointer mid-drag.
    let at = s.settings.text_drag.unwrap_or(s.text_size.step() as f32);
    let shown = TextSize::at_step(at);
    let slider = Slider::new("settings/text-size", at)
        .range(0.0..=4.0)
        .step(1.0)
        .keyboard_step(1.0)
        .label("Text size")
        .hide_label()
        .value_text(shown.label())
        .width(200.0)
        .on_change_tx(|s: &mut App, value: f32, done: bool, tx: &mut Tx| {
            if done {
                s.settings.text_drag = None;
                s.set_text_size(TextSize::at_step(value), tx);
            } else {
                s.settings.text_drag = Some(value);
            }
        })
        .on_cancel(|s: &mut App| s.settings.text_drag = None)
        .build(k);
    let a = |size: f32| text("A").font(rune::TextStyle { size, ..k.ty.ui_medium }).color(k.c.text_muted).a11y_hidden();
    row()
        .gap(10.0)
        .items_center()
        .flex_wrap()
        .child(row().gap(8.0).items_center().child(a(11.0)).child(slider).child(a(17.0)))
        .child(text(shown.label()).font(k.ty.ui).color(k.c.text_muted).key("settings/text-size-label"))
}

fn lock_after(s: &App, k: &Kit, layer: &mut Vec<El>) -> El {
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
    let about = "Money counts from your last activity in each book, even after you switch books or quit. Changing the time applies to open books right away. “Every time the app opens” has no timer and asks again on launch. All books with passwords lock when this Mac locks or sleeps.";
    row().gap(6.0).items_center().child(pick).child(info(s, k, layer, "settings/lock-info", "About asking again", about))
}

fn log_file(s: &App, k: &Kit) -> El {
    // Scenes show where the real app writes it; they never write one.
    let path = s.log.path().map(|p| p.to_path_buf()).or_else(|| s.settings.shown_log.clone());
    let Some(path) = path else {
        return text("No log is being kept in this session.").font(k.ty.ui).color(k.c.text_muted).wrap();
    };
    let reveal_to = path.clone();
    let reveal = small(super::reveal_label())
        .icon(&icons::FOLDER)
        .on_press(move |s: &mut App, tx: &mut Tx| {
            // The file is there once something has been written; its folder is the fall-back.
            let shown = tx.reveal_path(&reveal_to).or_else(|_| tx.reveal_path(reveal_to.parent().unwrap_or(&reveal_to)));
            if let Err(e) = shown {
                s.log.line("app", format!("the log couldn't be shown in Finder ({e})"));
            }
        })
        .build(k)
        .key("settings/log/reveal");
    let copy = small("Copy log").on_press(|s: &mut App, tx: &mut Tx| s.copy_log(tx)).build(k).key("settings/log/copy");
    let mut c = col()
        .gap(8.0)
        .child(text(shorten_home(&path.display().to_string())).font(theme::tabular(k.ty.mono)).color(k.c.text_base).selectable(true).wrap())
        .child(row().gap(8.0).child(reveal).child(copy));
    if let Some(n) = s.settings.log_copied {
        let words = if n == 0 { "Nothing has been logged yet, so nothing was copied.".to_owned() } else { format!("Copied the newest {n} line{}. Paste them into a message.", if n == 1 { "" } else { "s" }) };
        c = c.child(text(words).font(k.ty.small).color(k.c.text_muted).wrap().role("status").key("settings/log/copied"));
    }
    c
}

/// "This Mac".
pub fn this_mac(s: &App, k: &Kit, layer: &mut Vec<El>, pad: f32) -> El {
    card(k)
        .key("settings/mac")
        .px(24.0)
        .pt(18.0)
        .pb(10.0)
        .child(super::heading(k, "This Mac").mb(12.0))
        .child(line(k, pad, "settings/version", "Version", version(s, k)))
        .child(line(k, pad, "settings/appearance-line", "Appearance", appearance(s, k)))
        .child(line(k, pad, "settings/text-size-line", "Text size", text_size(s, k)))
        .child(line(k, pad, "settings/lock-after-line", "Ask for a book's password again", lock_after(s, k, layer)))
        .children((!s.folder_read_only()).then(|| line(k, pad, "settings/backups", "Backups", crate::backups::mac_line(s, k))))
        .child(line(k, pad, "settings/log", "Log file", log_file(s, k)))
}
