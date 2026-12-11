//! A brand-new file: what Money does, and the first step.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

use super::card;
use crate::app::{App, Route};
use crate::ui::theme::SECTION_TITLE;
use crate::ui::{PageHeader, icons, page};

const FEATURES: [(&rune::Icon, &str, &str); 3] = [
    (
        &icons::NET_WORTH,
        "Net worth",
        "Record your accounts' balances every month or so, and watch your net worth change.",
    ),
    (
        &icons::EXPENSES,
        "Expenses",
        "Log bills as you pay them to see the year's spending and utilities against last year's.",
    ),
    (
        &icons::PROJECTIONS,
        "Projections",
        "See where your net worth is heading under scenarios you set: cautious, expected, hopeful.",
    ),
];

pub fn view(_s: &App, k: &Kit) -> El {
    let header = PageHeader::new("Welcome to Money")
        .subtitle("What you own and owe, what you spend, and where it's heading")
        .build(k);
    let feature = |(glyph, title, line): (&'static rune::Icon, &str, &str)| {
        col()
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .gap(8.0)
            .child(row().size(36.0, 36.0).radius(10.0).center().fill(k.c.hover).child(icon(glyph, 18.0).color(k.c.icon_base)))
            .child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base))
            .child(text(line.to_owned()).font(k.ty.ui).color(k.c.text_muted).wrap())
    };
    let features = row().w_full().gap(28.0).children(FEATURES.into_iter().map(feature));
    let start = Button::new("Add your accounts")
        .variant(ButtonVariant::Contrast)
        .on_press(|s: &mut App, _: &mut Tx| s.navigate(Route::NetWorth))
        .build(k)
        .key("overview/start");
    let bills = Button::new("Start with bills")
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut App, _: &mut Tx| s.navigate(Route::Expenses))
        .build(k)
        .key("overview/start-bills");
    let step = row()
        .w_full()
        .gap(16.0)
        .items_center()
        .flex_wrap()
        .pt(24.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(240.0)
                .gap(2.0)
                .child(text("First, add your accounts").font(SECTION_TITLE).color(k.c.text_base).role("heading"))
                .child(
                    text("Bank accounts, investments, property and debts. Their balances come next.")
                        .font(k.ty.ui)
                        .color(k.c.text_muted)
                        .wrap(),
                ),
        )
        .child(row().gap(8.0).items_center().child(bills).child(start));
    let body = card(k).key("overview/welcome").w_full().padding(28.0).gap(28.0).child(features).child(step);
    let privacy = text("Everything stays in one file on this Mac: no bank connections, no sign-in, nothing sent anywhere.")
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap();
    page(k, "overview", header, [body, privacy])
}
