//! A book with nothing in it yet: it names the book, says nothing is shared with the others,
//! gives the three first steps, and says where its file is.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::books::folder::file_name;
use crate::books::new_book::code;
use crate::ui::book::book_tile;
use crate::ui::theme;
use crate::ui::{card, icons, page};

pub fn view(s: &App, k: &Kit, layout: crate::ui::Layout) -> El {
    let name = s.book_name().to_owned();
    let shared = "This book has its own file. Nothing is shared with your other books.";
    let head = row()
        .w_full()
        .gap(16.0)
        .items_center()
        .pb(24.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(book_tile(k, s.book_color(), s.book_icon(), 48.0))
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .gap(4.0)
                .child(text(format!("{name} is a new, empty book")).font(theme::PAGE_TITLE).color(k.c.text_base).role("heading").wrap())
                .child(text(shared).font(k.ty.ui).color(k.c.text_muted).wrap()),
        );
    let steps = [
        ("Add accounts", "Start with savings or a loan. Enter today's balance if you know it."),
        ("Record balances", "Fill in missing balances later. Update them monthly to see what changed."),
        ("Log bills", "You can also start with bills. Add each one as you pay it."),
    ];
    let steps = row().w_full().gap(24.0).pt(24.0).children(steps.into_iter().map(|(title, line)| {
        col().grow(1.0).w(0.0).min_w(0.0).gap(4.0)
            .child(text(title).font(theme::CARD_LABEL).color(k.c.text_base).role("heading"))
            .child(text(line).font(k.ty.ui).color(k.c.text_muted).wrap())
    }));
    let body = card(k).key("overview/welcome").padding(24.0).child(head).child(steps);
    let created = s.books.created.as_deref() == Some(name.as_str());
    let mut file = row()
        .key("overview/file")
        .items_center()
        .flex_wrap()
        .child(icon(&icons::FILE, 16.0).color(k.c.icon_muted).mr(8.0))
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
