//! A book with nothing in it yet: it names the book, says nothing is shared with the others,
//! gives the three first steps, and says where its file is.
//!
//! Keys: `overview/welcome`, the buttons `overview/start` (Add accounts) and
//! `overview/start-bills`, `overview/reveal`.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

use crate::app::App;
use crate::books::folder::file_name;
use crate::books::new_book::code;
use crate::ui::book::book_tile;
use crate::ui::theme::{self, SECTION_TITLE};
use crate::ui::{card, icons, page};

pub fn view(s: &App, k: &Kit, layout: crate::ui::Layout) -> El {
    let name = s.book_name().to_owned();
    let others: Vec<String> = s.books.list.iter().map(|b| b.name.clone()).filter(|n| *n != name).collect();
    let shared = match others.as_slice() {
        [] => "Everything here stays in this book's own file. Add another book whenever someone else's money needs keeping apart.".to_owned(),
        [one] => format!("Nothing here is shared with {one}, and nothing you add here will show up in theirs."),
        [rest @ .., last] => format!("Nothing here is shared with {} or {last}, and nothing you add here will show up in theirs.", rest.join(", ")),
    };
    let ink = theme::book_ink(k, s.book_color());
    let head = row()
        .w_full()
        .gap(20.0)
        .items_center()
        .pb(24.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(book_tile(k, s.book_color(), s.book_icon(), 52.0))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .child(text(format!("{name} is a new, empty book")).font(rune::TextStyle { size: 22.0, line_height: 28.0, ..theme::WELCOME_TITLE }).color(k.c.text_base).role("heading").wrap())
                .child(text(shared).font(k.ty.ui).color(k.c.text_muted).wrap()),
        );
    let steps = [
        ("Add accounts", format!("A savings account, a 529, a loan: whatever {name} has. Their balances come next.")),
        ("Record balances", "Type today's balances to take the first snapshot. Do it again each month and net worth draws itself.".to_owned()),
        ("Log bills", "Add bills as they're paid to see the year's spending and utilities build up.".to_owned()),
    ];
    let step = |(i, (title, line)): (usize, (&str, String))| {
        col()
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .gap(6.0)
            .child(row().size(24.0, 24.0).radius(12.0).center().fill(ink.alpha(0.14)).child(text((i + 1).to_string()).font(k.ty.small_medium).color(ink)))
            .child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).mt(6.0))
            .child(text(line).font(k.ty.ui).color(k.c.text_muted).wrap())
    };
    let steps = row().w_full().gap(28.0).py(24.0).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).children(steps.into_iter().enumerate().map(step));
    let start = Button::new("Add accounts").disabled(crate::ui::edits::locked()).variant(ButtonVariant::Contrast).on_press(crate::menu::add_account).build(k).key("overview/start");
    let bills = Button::new("Start with bills").disabled(crate::ui::edits::locked()).variant(ButtonVariant::Neutral).on_press(crate::menu::add_bill).build(k).key("overview/start-bills");
    let cta = row()
        .w_full()
        .gap(16.0)
        .items_center()
        .flex_wrap()
        .pt(20.0)
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(240.0)
                .gap(2.0)
                .child(text(format!("First, add {name}'s accounts")).font(SECTION_TITLE).color(k.c.text_base).role("heading"))
                .child(text("Or skip straight to bills if that's all you want to track for now.").font(k.ty.ui).color(k.c.text_muted).wrap()),
        )
        .child(row().gap(8.0).items_center().child(bills).child(start));
    let body = card(k).key("overview/welcome").padding(28.0).child(head).child(steps).child(cta);
    let created = s.books.created.as_deref() == Some(name.as_str());
    let mut file = row()
        .key("overview/file")
        .px(4.0)
        .items_center()
        .flex_wrap()
        .child(icon(&icons::FILE, 14.0).color(k.c.icon_muted).mr(8.0))
        .child(text(format!("{name}'s file is ")).font(k.ty.ui).color(k.c.text_muted))
        .child(code(k, &file_name(&name)))
        .child(
            text(if created { ", created just now beside your other books." } else { ", in Money's Books folder." })
                .font(k.ty.ui)
                .color(k.c.text_muted),
        );
    if let Some(path) = s.book_path() {
        let reveal = crate::ui::buttons::section_action(if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in folder" })
            .on_press(move |_: &mut App, tx: &mut Tx| {
                tx.reveal_path(&path).ok();
            })
            .build(k)
            .key("overview/reveal");
        file = file.child(reveal.ml(8.0));
    }
    // (A book that came from the old file with no accounts or bills still gets its note.)
    page(k, layout, "overview", crate::books::note::view(s, k).into_iter().chain([body, file]))
}
