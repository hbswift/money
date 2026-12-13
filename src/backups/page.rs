//! The Backups page (windows 02–05, 09) and the two lines in Settings that lead to it
//! (windows 01 and 07).
//!
//! Keys: `backups/back`; `backups/where` (the card) with `backups/always-info`,
//! `backups/choose`, `backups/change`, `backups/stop`; `backups/warning` with
//! `backups/retry`; `backups/history` with `backups/scope`, the book list `backups/book`
//! (trigger `backups/book-trigger`, rows `backups/book/{n}`), `backups/count`,
//! `backups/reveal`, `backups/deleted-note`, the table `backups/table` (rows
//! `backups/row-{n}`, buttons `backups/restore-{n}`, newest first), `backups/empty`.
//! In Settings: `settings/backups` (This Mac) with `settings/backups/manage`, and
//! `settings/book-backups` (This book) with `settings/book-backups/view`.

use rune::{Cx, El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Menu, MenuItem, SegmentedControl};

use super::state::{Copy, Failure, History, Status, count_words, destination_name, size_words, time_words};
use crate::app::App;
use crate::model::Date;
use crate::ui::book::book_tile;
use crate::ui::{EmptyState, Screen, TopBar, buttons, card, icons, theme};

/// What the page says under Restore's buttons.
pub const RESTORE_HINT: &str = "Restore opens the import preview. It makes a new book and leaves every existing book unchanged.";
/// The "i" beside Always on.
pub const ABOUT_HISTORY: &str = "Before a change replaces a book, Money keeps the previous version. It keeps one copy a day for 30 days, then one a month for a year. Each copy keeps the password the book had then, if any. Restoring makes a new book.";

/// The page's layout at this width: the design's compact one below 682 points of content.
#[derive(Clone, Copy)]
pub struct Fit {
    pub compact: bool,
    /// The content's width (W).
    pub width: f32,
    /// The rows the table shows before it scrolls.
    pub rows: usize,
}

impl Fit {
    pub fn of(s: &App, cx: &Cx<App>, warning: bool) -> Fit {
        let (w, h) = cx.window_size();
        let sidebar = if s.sidebar.is_open() { s.sidebar.width() } else { 0.0 };
        let width = (w - sidebar).min(theme::PAGE_MAX_W) - 2.0 * theme::PAGE_PAD;
        let compact = width <= 681.0;
        // Eight rows in the default window (six under a warning), four in the smallest (two),
        // and more as the window grows taller.
        let (base, rest, row) = if compact { (4.0, 560.0, 36.0) } else { (8.0, 760.0, 38.0) };
        let more = ((h - rest) / row).floor().max(0.0);
        let rows = (base + more - if warning { 2.0 } else { 0.0 }).max(2.0) as usize;
        Fit { compact, width, rows }
    }
}

/// `today at 9:00 AM`, or `Nov 16, 2026 at 6:40 PM`.
pub fn when_words(at: chrono::NaiveDateTime, today: Date) -> String {
    if at.date() == today.naive() {
        format!("today at {}", time_words(at))
    } else {
        format!("{} at {}", Date::from_naive(at.date()).short(), time_words(at))
    }
}

/// The extra folder's line under its path.
pub fn folder_status(s: &App) -> Option<String> {
    let f = s.backups.state.folder.as_ref()?;
    if s.backups.checking {
        return Some("Checking folder\u{2026}".into());
    }
    Some(match (f.last_ok, f.failure) {
        (Some(at), _) if at.date() == s.today.naive() => format!("Last copied {}", when_words(at, s.today)),
        (Some(at), _) => {
            let days = (s.today.naive() - at.date()).num_days();
            let ago = if days == 1 { "1 day ago".to_owned() } else { format!("{days} days ago") };
            format!("Last copied {} \u{b7} {ago}", when_words(at, s.today))
        }
        (None, Some(_)) => "No copy made yet".into(),
        (None, None) => "Waiting for the next backup".into(),
    })
}

fn small(label: &str, variant: ButtonVariant) -> Button {
    Button::new(label).variant(variant).control_size(ControlSize::Small)
}

/// A label on the left (164 points, 121 compact), the value on the right, a hairline above.
fn line(k: &Kit, fit: Fit, key: &str, label: &str, value: El) -> El {
    let (w, gap, py) = if fit.compact { (121.0, 8.0, 8.0) } else { (164.0, 16.0, 12.0) };
    row()
        .key(key.to_owned())
        .w_full()
        .gap(gap)
        .py(py)
        .items_start()
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
        .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_muted).w(w).mt(4.0))
        .child(value.grow(1.0).shrink().min_w(0.0))
}

fn mono(k: &Kit, fit: Fit) -> rune::TextStyle {
    rune::TextStyle { size: if fit.compact { 11.7 } else { 12.0 }, ..k.ty.mono }
}

/// "Where backups go": always on here, and the extra folder.
fn where_card(s: &App, k: &Kit, layer: &mut Vec<El>, fit: Fit) -> El {
    let sub = |t: &str| text(t.to_owned()).font(rune::TextStyle { size: if fit.compact { 12.4 } else { k.ty.ui.size }, ..k.ty.ui }).color(k.c.text_muted).wrap();
    let info = crate::ui::info::info_tip(k, layer, "backups/always-info", "About backups on this Mac", ABOUT_HISTORY, s.backups.info, |s: &mut App, open: bool| s.backups.info = open);
    let here = col()
        .gap(2.0)
        .child(row().gap(8.0).items_center().child(text("Always on").font(k.ty.ui_medium).color(k.c.text_base)).child(info))
        .child(sub("One copy a day for 30 days, then one a month for a year."));
    let folder = match &s.backups.state.folder {
        Some(f) => {
            let status = folder_status(s).unwrap_or_default();
            let words = col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(3.0)
                .child(
                    row()
                        .gap(8.0)
                        .items_center()
                        .child(icon(&icons::FOLDER, 16.0).color(k.c.icon_muted))
                        .child(text(f.path.display().to_string()).font(mono(k, fit)).color(k.c.text_base).selectable(true).wrap().shrink().min_w(0.0)),
                )
                .child(text(status).font(rune::TextStyle { size: if fit.compact { 11.7 } else { k.ty.small.size }, ..k.ty.small }).color(k.c.text_muted).wrap().key("backups/folder-status"));
            let change = small("Change\u{2026}", ButtonVariant::Neutral).on_press(|s: &mut App, tx: &mut Tx| s.choose_backup_folder(tx)).build(k).key("backups/change");
            let stop = small("Stop\u{2026}", ButtonVariant::Ghost).on_press(|s: &mut App, _: &mut Tx| s.backups.stopping = true).build(k).key("backups/stop");
            row().w_full().gap(if fit.compact { 6.0 } else { 8.0 }).items_center().flex_wrap().child(words).child(change).child(stop)
        }
        None => row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(text("No folder chosen").font(k.ty.ui).color(k.c.text_base).grow(1.0).shrink().min_w(0.0))
            .child(small("Choose folder\u{2026}", ButtonVariant::Neutral).icon(&icons::FOLDER).on_press(|s: &mut App, tx: &mut Tx| s.choose_backup_folder(tx)).build(k).key("backups/choose")),
    };
    let (pt, px, pb) = if fit.compact { (12.0, 15.0, 4.0) } else { (15.0, 22.0, 6.0) };
    let title = rune::TextStyle { size: if fit.compact { 16.0 } else { theme::SECTION_TITLE.size }, ..theme::SECTION_TITLE };
    card(k)
        .key("backups/where")
        .w_full()
        .pt(pt)
        .px(px)
        .pb(pb)
        .child(
            row()
                .w_full()
                .min_h(28.0)
                .gap(10.0)
                .items_center()
                .child(text("Where backups go").font(title).color(k.c.text_base).role("heading").grow(1.0).shrink().min_w(0.0))
                .child(text("All books on this Mac").font(k.ty.ui).color(k.c.text_muted)),
        )
        .child(rune::el().h(if fit.compact { 7.0 } else { 12.0 }))
        .child(line(k, fit, "backups/here", "On this Mac", here))
        .child(line(k, fit, "backups/folder", "Another folder", folder))
}

/// An amber note with a heading, its words and an optional button (the folder that isn't
/// there, a deleted book's deadline).
pub fn warning(k: &Kit, key: &str, heading: String, words: String, action: Option<El>, compact: bool) -> El {
    let body = rune::TextStyle { size: if compact { 12.4 } else { k.ty.ui.size }, line_height: if compact { 17.0 } else { 19.0 }, ..k.ty.ui };
    row()
        .key(key.to_owned())
        .w_full()
        .gap(9.0)
        .px(if compact { 10.0 } else { 13.0 })
        .py(if compact { 8.0 } else { 11.0 })
        .items_center()
        .radius(10.0)
        .fill(k.c.warning.bg)
        .border(1.0, k.c.warning.border)
        .role("status")
        .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(2.0)
                .child(text(heading).font(rune::TextStyle { size: body.size, ..k.ty.ui_medium }).color(k.c.text_base).wrap())
                .children((!words.is_empty()).then(|| text(words).font(body).color(k.c.text_base).wrap())),
        )
        .children(action)
}

fn folder_warning(s: &App, k: &Kit, fit: Fit) -> Option<El> {
    let f = s.backups.state.folder.as_ref()?;
    let name = destination_name(&f.path);
    let (heading, words) = match f.failure? {
        Failure::Unavailable => (format!("{name} is unavailable"), "Reconnect the disk to resume copying. Money is still saving on this Mac.".to_owned()),
        Failure::Failed => (format!("Couldn\u{2019}t copy to {name}"), "Check free space and access to the folder. Money is still saving on this Mac.".to_owned()),
    };
    let retry = small("Try again", ButtonVariant::Neutral).disabled(s.backups.checking).on_press(|s: &mut App, _: &mut Tx| s.retry_backup_folder()).build(k).key("backups/retry");
    Some(warning(k, "backups/warning", heading, words, Some(retry), fit.compact))
}

/// A book the history's list offers.
pub struct Pick<'a> {
    pub name: String,
    pub color: crate::model::BookColor,
    pub icon: crate::model::BookIcon,
    pub history: Option<&'a History>,
}

/// The books the history's list offers in the scope shown (the folder's books, or the
/// deleted ones with copies left), and the one shown: the one chosen, else the open book,
/// else the first.
pub fn shown(s: &App) -> (Vec<Pick<'_>>, Option<usize>) {
    let st = &s.backups.state;
    if s.backups.deleted_scope || s.backups.recovery {
        let list: Vec<Pick> = st.deleted().map(|h| Pick { name: h.name.clone(), color: h.color, icon: h.icon, history: Some(h) }).collect();
        let at = s.backups.chosen_deleted.as_ref().and_then(|d| list.iter().position(|p| p.history.is_some_and(|h| &h.dir == d)));
        let at = at.or((!list.is_empty()).then_some(0));
        return (list, at);
    }
    let list: Vec<Pick> = s
        .books
        .list
        .iter()
        .map(|b| {
            let open = s.book.as_deref() == Some(b.name.as_str());
            let (color, icon) = if open { (s.book_color(), s.book_icon()) } else { (b.color().unwrap_or_default(), b.icon()) };
            Pick { name: b.name.clone(), color, icon, history: st.live(&b.name) }
        })
        .collect();
    let want = s.backups.chosen.clone().or_else(|| s.book.clone()).unwrap_or_default();
    let at = list.iter().position(|p| p.name.to_lowercase() == want.to_lowercase()).or((!list.is_empty()).then_some(0));
    (list, at)
}

/// What the book list calls a book: a deleted one whose name repeats says when it went.
fn label_of(p: &Pick, all: &[Pick]) -> String {
    match p.history.and_then(|h| h.deleted) {
        Some(d) if all.iter().filter(|o| o.name.to_lowercase() == p.name.to_lowercase()).count() > 1 => format!("{} \u{b7} deleted {}", p.name, d.short()),
        _ => p.name.clone(),
    }
}

/// The book whose history shows, and the list to pick another.
pub(super) fn book_menu(s: &App, k: &Kit, layer: &mut Vec<El>, list: &[Pick], at: usize) -> El {
    let Some(pick) = list.get(at) else { return rune::el() };
    let name = label_of(pick, list);
    let trigger = row()
        .h(32.0)
        .px(14.0)
        .gap(9.0)
        .items_center()
        .radius(16.0)
        .fill(theme::card_fill(k))
        .border(1.0, k.c.border_base)
        .role("button")
        .label(format!("Book for backup history, {name}"))
        .focusable(true)
        .expanded(s.backups.book_menu)
        .on_press(|s: &mut App, _: &mut Tx| s.backups.book_menu = !s.backups.book_menu)
        .child(book_tile(k, pick.color, pick.icon, 21.0))
        .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().max_w(220.0))
        .child(icon(&icons::CHEVRON_DOWN, 13.0).color(k.c.icon_muted));
    let trigger = k.focus_ring(k.interactive(trigger.key("backups/book-button")), 2.0, 1.0);
    let mut menu = Menu::new("backups/book").trigger(trigger).open(s.backups.book_menu).min_width(220.0).on_close(|s: &mut App| s.backups.book_menu = false).group_label("Book for backup history");
    for (n, p) in list.iter().enumerate() {
        let book = p.name.clone();
        let dir = p.history.filter(|h| h.deleted.is_some()).map(|h| h.dir.clone());
        menu = menu.item(
            MenuItem::new(label_of(p, list))
                .key(format!("backups/book/{n}"))
                .lead(book_tile(k, p.color, p.icon, 20.0))
                .checked(n == at)
                .on_select(move |s: &mut App| {
                    match &dir {
                        Some(d) => s.backups.chosen_deleted = Some(d.clone()),
                        None => s.backups.chosen = Some(book.clone()),
                    }
                    s.backups.book_menu = false;
                }),
        );
    }
    menu.build(k, layer)
}

/// The table's column widths at `width`: date, time, kept as, file, size, the button.
fn tracks(width: f32, compact: bool) -> ([f32; 6], f32, f32) {
    let (fr, fixed, gap, inset): (&[f32], &[f32], f32, f32) = if compact {
        (&[1.1, 0.76, 0.70, 0.96], &[66.0, 79.0], 4.0, 7.0)
    } else {
        (&[1.1, 0.8, 0.85, 1.1, 0.65], &[95.0], 11.0, 10.0)
    };
    let spare = (width - 2.0 * inset - 5.0 * gap - fixed.iter().sum::<f32>()).max(0.0);
    let total: f32 = fr.iter().sum();
    let mut w = [0.0f32; 6];
    for (i, f) in fr.iter().enumerate() {
        w[i] = spare * f / total;
    }
    for (i, f) in fixed.iter().enumerate() {
        w[fr.len() + i] = *f;
    }
    (w, gap, inset)
}

pub(super) fn table(k: &Kit, fit: Fit, h: &History) -> El {
    let (w, gap, inset) = tracks(fit.width, fit.compact);
    let row_h = if fit.compact { 36.0 } else { 38.0 };
    let cell = |e: El, i: usize| e.w(w[i]).shrink().min_w(0.0);
    let end = |t: El, i: usize| row().w(w[i]).justify_end().items_center().child(t);
    let rule = |r: El| r.border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
    let head_text = |t: &str| text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
    let header = rule(
        row()
            .w_full()
            .h(31.0)
            .px(inset)
            .gap(gap)
            .items_center()
            .child(cell(head_text("Backup date"), 0))
            .child(cell(head_text("Time"), 1))
            .child(cell(head_text("Kept as"), 2))
            .child(cell(head_text("File"), 3))
            .child(end(head_text("Size"), 4))
            .child(row().w(w[5]).label("Actions")),
    );
    let mut link = k.clone();
    link.c.text_base = k.c.text_accent;
    link.ty.small_medium = theme::body(13.1, 530.0, 18.0);
    let rows = h.copies.iter().enumerate().map(|(n, c): (usize, &Copy)| {
        let day = Date::from_naive(c.at.date()).short();
        let time = time_words(c.at);
        let restore_label = format!("Restore {} from {day} at {time}\u{2026}", h.name);
        let (path, book, at) = (c.path.clone(), h.name.clone(), c.at);
        let restore = buttons::section_action("Restore\u{2026}")
            .help(restore_label.clone())
            .on_press(move |s: &mut App, _: &mut Tx| s.restore_backup(path.clone(), book.clone(), at))
            .build(&link)
            .label(restore_label)
            .key(format!("backups/restore-{n}"));
        let (glyph, kind) = if c.encrypted { (&icons::LOCK, "Encrypted") } else { (&icons::FILE, "Readable") };
        let file = row().gap(7.0).items_center().child(icon(glyph, 14.0).color(k.c.icon_muted)).child(text(kind).font(k.ty.ui).color(k.c.text_base).single_line());
        rule(
            row()
                .key(format!("backups/row-{n}"))
                .w_full()
                .h(row_h)
                .px(inset)
                .gap(gap)
                .items_center()
                .child(cell(text(day).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate(), 0))
                .child(cell(text(time).font(k.ty.ui).color(k.c.text_muted).single_line(), 1))
                .child(cell(text(c.kept.label()).font(k.ty.ui).color(k.c.text_muted).single_line(), 2))
                .child(cell(file, 3))
                .child(end(text(size_words(c.size)).font(theme::tabular(k.ty.ui)).color(k.c.text_muted).single_line(), 4))
                .child(end(restore, 5)),
        )
    });
    let body = col().w_full().children(rows);
    let body = if h.copies.len() > fit.rows {
        k.scroll_bar(col().key("backups/table-rows").w_full().h(fit.rows as f32 * row_h).scroll(rune::ScrollSpec::default()).child(body))
    } else {
        body
    };
    col().key("backups/table").w_full().role("table").label(format!("Backups of {} on this Mac", h.name)).child(header).child(body)
}

/// "Show in Finder ›" for a folder of the history.
fn reveal_link(k: &Kit, key: &str, dir: std::path::PathBuf) -> El {
    buttons::link(k, key, if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in folder" }.to_owned(), move |s: &mut App, tx: &mut Tx| {
        if let Err(e) = tx.reveal_path(&dir) {
            s.log.line("app", format!("{} couldn't be shown in Finder ({e})", dir.display()));
        }
    })
}

fn hint(k: &Kit) -> El {
    row()
        .key("backups/hint")
        .w_full()
        .gap(7.0)
        .items_start()
        .child(icon(&icons::INFO, 14.0).color(k.c.icon_muted).mt(2.0).a11y_hidden())
        .child(text(RESTORE_HINT).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).shrink().min_w(0.0))
}

/// "History on this Mac": a book (live or deleted), its copies, and Restore.
fn history(s: &App, k: &Kit, layer: &mut Vec<El>, fit: Fit) -> El {
    let scope = SegmentedControl::new(&["Books", "Deleted books"], Some(usize::from(s.backups.deleted_scope)))
        .label("Backup history")
        .fit()
        .on_pick(|s: &mut App, i: usize, _: &mut Tx| {
            s.backups.deleted_scope = i == 1;
            s.backups.book_menu = false;
        })
        .build(&theme::segments(k))
        .key("backups/scope");
    let head = row()
        .w_full()
        .min_h(30.0)
        .gap(8.0)
        .items_center()
        .child(text("History on this Mac").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0).shrink().min_w(0.0))
        .child(row().child(scope));
    let mut c = col().key("backups/history").w_full().gap(if fit.compact { 10.0 } else { 13.0 }).child(head);
    match &s.backups.state.status {
        Status::Loading => return c.child(text("Reading backups\u{2026}").font(k.ty.ui).color(k.c.text_muted).role("status").key("backups/loading")),
        Status::Failed(_) => {
            let retry = small("Try again", ButtonVariant::Neutral).on_press(|s: &mut App, _: &mut Tx| s.refresh_backups()).build(k).key("backups/list-retry");
            c = c.child(warning(k, "backups/list-error", "Money couldn\u{2019}t read this backup history.".into(), String::new(), Some(retry), fit.compact));
            // The history's folder can still be shown, whatever couldn't be read in it.
            if let Some(dir) = s.books.folder().and_then(|f| f.parent().map(|p| p.join(super::history::BACKUPS_DIR))) {
                c = c.child(row().w_full().justify_end().child(reveal_link(k, "backups/list-reveal", dir)));
            }
            return c;
        }
        Status::Ready => {}
    }
    let (list, at) = shown(s);
    if s.backups.deleted_scope && list.is_empty() {
        let empty = EmptyState::new("No backups of deleted books", "After you delete a book, its backups stay here for 60 days.")
            .icon(&icons::FOLDER)
            .neutral_action("backups/show-books", "Show books", &icons::BOOK, |s: &mut App, _: &mut Tx| s.backups.deleted_scope = false)
            .short()
            .build(k)
            .key("backups/empty");
        return c.child(empty);
    }
    let pick = at.and_then(|i| list.get(i)).and_then(|p| p.history);
    let name = at.and_then(|i| list.get(i)).map(|p| p.name.clone()).unwrap_or_else(|| s.book_name().to_owned());
    let copies = pick.map_or(0, |h| h.copies.len());
    let mut bar = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(book_menu(s, k, layer, &list, at.unwrap_or(0)))
        .child(text(count_words(copies)).font(k.ty.small).color(k.c.text_muted).key("backups/count"))
        .child(rune::el().grow(1.0));
    if let Some(h) = pick.filter(|h| !h.copies.is_empty()) {
        bar = bar.child(reveal_link(k, "backups/reveal", h.dir.clone()));
    }
    c = c.child(bar);
    if let Some(h) = pick
        && let (Some(on), Some(until)) = (h.deleted, h.deadline())
    {
        let mut words = format!("Money keeps these backups for 60 days, until {}.", until.short());
        if let Some(f) = &s.backups.state.folder {
            words.push_str(&format!(" Files in {} will stay there.", destination_name(&f.path)));
        }
        c = c.child(warning(k, "backups/deleted-note", format!("{} was deleted on {}", h.name, on.short()), words, None, fit.compact));
    }
    match pick.filter(|h| !h.copies.is_empty()) {
        Some(h) => c.child(table(k, fit, h)).child(hint(k)),
        None => c.child(
            EmptyState::new(format!("No backups of {name} yet"), "The first time you save a change, Money keeps the previous version here. You can also import a backup from a folder.")
                .icon(&icons::FOLDER)
                .neutral_action("backups/import", "Import a Money file\u{2026}", &icons::IMPORT, |s: &mut App, tx: &mut Tx| s.open_import(tx))
                .short()
                .build(k)
                .key("backups/empty"),
        ),
    }
}

/// The Backups page, under Settings.
pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let missing = s.backups.state.folder.as_ref().is_some_and(|f| f.failure.is_some());
    let deleted_note = s.backups.deleted_scope && shown(s).1.is_some();
    let fit = Fit::of(s, cx, missing || deleted_note);
    let mut link = k.clone();
    link.c.text_base = k.c.text_accent;
    link.c.icon_base = k.c.text_accent;
    let back = buttons::section_action("Settings")
        .control_size(ControlSize::Regular)
        .icon(&icons::CHEVRON_LEFT)
        .help("Back to Settings")
        .on_press(|s: &mut App, _: &mut Tx| s.close_backups())
        .build(&link)
        .label("Back to Settings")
        .ml(-16.0)
        .mr(-5.0)
        .key("backups/back");
    let mut sections = vec![where_card(s, k, layer, fit)];
    sections.extend(folder_warning(s, k, fit));
    sections.push(history(s, k, layer, fit));
    // The design's compact page has 16 between its sections.
    let gap = if fit.compact { 16.0 } else { theme::SECTION_GAP };
    TopBar::new("Backups").back(back).over(crate::ui::page_gapped(k, "backups/page", gap, sections))
}

/// Settings › This Mac › Backups (window 01).
pub fn mac_line(s: &App, k: &Kit) -> El {
    let st = &s.backups.state;
    let any = st.books.iter().any(|h| !h.copies.is_empty());
    let (first, second) = match &st.folder {
        Some(f) if f.failure == Some(Failure::Unavailable) => (format!("{} is unavailable", destination_name(&f.path)), folder_status(s)),
        Some(f) => (format!("On this Mac and in {}", destination_name(&f.path)), folder_status(s)),
        None => ("On this Mac".to_owned(), (!any && st.status == Status::Ready).then(|| "No backups yet".to_owned())),
    };
    let words = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(2.0)
        .child(text(first).font(k.ty.ui_medium).color(k.c.text_base).wrap())
        .children(second.map(|t| text(t).font(k.ty.small).color(k.c.text_muted).wrap()));
    row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(words)
        .child(buttons::link(k, "settings/backups/manage", "Manage backups".into(), |s: &mut App, tx: &mut Tx| s.open_backups(false, tx)))
}

/// Settings › This book › Backups (window 07).
pub fn book_line(s: &App, k: &Kit) -> El {
    let latest = st_latest(s);
    let words = match latest {
        Some(at) => format!("Most recent copy {}", when_words(at, s.today)),
        None => "No backups yet".to_owned(),
    };
    row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
        .children(s.backups.said.clone().map(|t| text(t).font(k.ty.small).color(k.c.text_muted).role("status").key("settings/book-backups/said")))
        .child(buttons::link(k, "settings/book-backups/view", "View backups".into(), |s: &mut App, tx: &mut Tx| s.open_backups(true, tx)))
}

fn st_latest(s: &App) -> Option<chrono::NaiveDateTime> {
    s.backups.state.live(s.book_name()).and_then(|h| h.copies.first()).map(|c| c.at)
}
