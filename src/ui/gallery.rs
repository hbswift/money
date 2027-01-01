//! Every shared widget on one page, for review in both themes: `--scene widgets` (and
//! `widgets-confirm` with the confirm dialog open). Not reachable from the sidebar.

use rune::{Cx, El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Kit, State};

use super::{
    AmountDraft, AmountField, ConfirmDialog, DateDraft, DateInput, DeltaBadge, EmptyState, LabeledInput, MoneyBarChart,
    MoneyLineChart, MoneyText, Screen, StatCard, TopBar, TextDraft, buttons, icons, page, section, theme,
};
use crate::app::{App, Route, Scene};
use super::book::{book_tile, color_choice, icon_choice};
use crate::model::{BookColor, BookIcon, Money, demo};

/// Drafts the gallery's fields edit.
#[derive(Default)]
pub struct Ui {
    pub amount: AmountDraft,
    pub bad_amount: AmountDraft,
    pub name: TextDraft,
    pub date: DateDraft,
    pub confirm: bool,
    pub hover: Option<usize>,
    pub book_color: BookColor,
    pub book_icon: BookIcon,
}

pub const SCENES: &[Scene] = &[
    ("widgets", |s| setup(s, false)),
    ("widgets-confirm", |s| setup(s, true)),
];

fn setup(s: &mut App, confirm: bool) {
    *s = App::scene(demo::data(), Route::Widgets);
    let g = &mut s.gallery;
    g.amount = AmountDraft::new(Some(Money::from_cents(123_450)));
    g.bad_amount = AmountDraft::with_text("12.345");
    g.bad_amount.validate("$", true);
    g.name = TextDraft::new("Everyday Checking");
    g.date = DateDraft::new(s.today);
    g.confirm = confirm;
    g.book_color = BookColor::Teal;
    g.book_icon = BookIcon::Sprout;
}

fn units(n: i64) -> Money {
    Money::from_units(n)
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let sym = s.money_fmt();
    let g = &s.gallery;
    let header = TopBar::new("Widgets")
        .subtitle("Shared components in src/ui")
        .action(Button::new("Secondary").build(k))
        .action(Button::new("Primary").variant(ButtonVariant::Contrast).build(k));

    let stats = row()
        .w_full()
        .gap(theme::TILE_GAP)
        .child(
            StatCard::new("Net worth", units(412_345), sym)
                .delta(DeltaBadge::new(units(8_120), Some(0.0201), sym))
                .caption("since Oct 1, 2026")
                .build(k)
                .grow(1.0)
                .w(0.0),
        )
        .child(
            StatCard::new("Liabilities", units(318_900), sym)
                .delta(DeltaBadge::new(units(-2_410), Some(-0.0075), sym).good_when_down())
                .build(k)
                .grow(1.0)
                .w(0.0),
        )
        .child(
            StatCard::new("Spent this year", units(24_310), sym)
                .delta(DeltaBadge::new(units(1_950), Some(0.087), sym).good_when_down())
                .caption("vs last year to date")
                .build(k)
                .grow(1.0)
                .w(0.0),
        );

    let amount_row = |label: &str, m: MoneyText| {
        row()
            .w_full()
            .h(28.0)
            .items_center()
            .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_muted).grow(1.0))
            .child(col().w(180.0).child(m.build(k).w_full()))
    };
    let money = col()
        .w_full()
        .child(amount_row("Plain", MoneyText::new(units(1_234_567), sym)))
        .child(amount_row("Negative", MoneyText::new(Money::from_cents(-5_000), sym)))
        .child(amount_row("Muted", MoneyText::new(units(980), sym).muted()))
        .child(amount_row("Change, up", MoneyText::new(units(1_204), sym).change()))
        .child(amount_row("Change, down", MoneyText::new(units(-310), sym).change()))
        .child(amount_row("Debt change, down (good)", MoneyText::new(units(-2_410), sym).change().good_when_down()))
        .child(amount_row("Compact", MoneyText::new(units(1_250_000), sym).compact()))
        .child(
            row()
                .gap(8.0)
                .pt(8.0)
                .child(DeltaBadge::new(units(8_120), Some(0.0201), sym).build(k))
                .child(DeltaBadge::new(units(-950), Some(-0.031), sym).build(k))
                .child(DeltaBadge::new(Money::ZERO, Some(0.0), sym).build(k)),
        );

    let form = row()
        .w_full()
        .gap(16.0)
        .child(
            col().grow(1.0).w(0.0).child(
                AmountField::new(&g.amount, sym)
                    .label("Amount")
                    .help("Accepts 1234.5, 1,234.50, $1,234.50, -50")
                    .build(k, |s: &mut App| &mut s.gallery.amount),
            ),
        )
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .child(AmountField::new(&g.bad_amount, sym).label("Invalid amount").build(k, |s: &mut App| &mut s.gallery.bad_amount)),
        )
        .child(col().grow(1.0).w(0.0).child(LabeledInput::new(&g.name, "Name").build(k, |s: &mut App| &mut s.gallery.name)))
        .child(col().w(200.0).child(DateInput::new(&g.date).label("Date").build(k, layer, |s: &mut App| &mut s.gallery.date)));

    let months: Vec<String> = (0..12).map(|i| s.today.add_months(i - 11).month_short().to_owned()).collect();
    let wave = |base: i64, step: i64, wobble: i64| -> Vec<Money> {
        (0..12).map(|i| units(base + step * i + wobble * ((i * 7) % 5 - 2))).collect()
    };
    let line = MoneyLineChart::new("gallery/line", sym)
        .label("Three scenarios")
        .labels(months.clone())
        .series("Conservative", wave(400_000, 4_000, 1_000))
        .series("Expected", wave(400_000, 7_000, 1_500))
        .series("Optimistic", wave(400_000, 10_000, 2_000))
        .hovered(g.hover)
        .on_hover(|s: &mut App, i| s.gallery.hover = i)
        .build(k);
    let bars = MoneyBarChart::new("gallery/bars", sym)
        .label("Spending by month")
        .bars(months.iter().zip(wave(2_000, 20, 300)).map(|(m, v)| (m.clone(), v)))
        .build(k);
    let charts = row().w_full().gap(16.0).child(col().grow(1.0).w(0.0).child(line)).child(col().grow(1.0).w(0.0).child(bars));

    let empty = EmptyState::new("No bills yet", "An empty state explains what the screen is for and offers the first step.")
        .icon(&icons::EXPENSES)
        .action("gallery/empty", "Add a bill", |_: &mut App, _: &mut Tx| {})
        .build(k);

    // A book's marks: the two choosers (the icons drawn in the chosen colour), and every icon
    // at each size the app draws a tile, each icon in another colour.
    let choice = |label: &str, control: El| col().gap(8.0).child(text(label.to_owned()).font(k.ty.ui_medium).color(k.c.text_base)).child(control);
    let choosers = row()
        .gap(32.0)
        .flex_wrap()
        .child(choice("Colour", color_choice(k, "gallery/book-color", g.book_color, |s: &mut App, c| s.gallery.book_color = c)))
        .child(choice("Icon", icon_choice(k, "gallery/book-icon", g.book_icon, g.book_color, |s: &mut App, i| s.gallery.book_icon = i)));
    let tiles = [16.0, 20.0, 22.0, 26.0, 40.0, 52.0].map(|side: f32| {
        row()
            .gap(8.0)
            .items_center()
            .child(text(format!("{side:.0}")).font(theme::tabular(k.ty.small)).color(k.c.text_muted).w(20.0))
            .children(BookIcon::ALL.into_iter().zip(BookColor::ALL).map(|(i, c)| row().size(52.0, side).center().child(book_tile(k, c, i, side))))
    });
    let marks = col().w_full().gap(16.0).child(choosers).child(col().gap(8.0).children(tiles));

    // Tags as chips: plain, one as long as a tag can be (shortened), and one with its "x".
    let chips = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(super::chip::chip(k, "reimbursable").key("gallery/chip-plain"))
        .child(super::chip::chip(k, "vacation 2027").key("gallery/chip-two"))
        .child(super::chip::Chip::<App>::new("the summer house we rent every other year").max_width(200.0).build(k).key("gallery/chip-long"))
        .child(
            super::chip::Chip::new("kitchen remodel")
                .on_remove("gallery/chip-removable/remove", |_: &mut App, _: &mut Tx| {})
                .build(k)
                .key("gallery/chip-removable"),
        );

    // Buttons: primary, secondary, section add, quiet row action, tinted danger, solid danger.
    let btns = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(buttons::primary("Primary").build(k).key("gallery/btn-primary"))
        .child(buttons::secondary("Secondary").build(k).key("gallery/btn-secondary"))
        .child(buttons::section_add("New item").build(k).key("gallery/btn-add"))
        .child(buttons::section_action("Rename").build(k).key("gallery/btn-action"))
        .child(buttons::build_danger(buttons::row_danger("Delete"), k).key("gallery/btn-danger-row"))
        .child(buttons::build_danger(buttons::form_danger("Delete account"), k).key("gallery/btn-danger-form"))
        .child(buttons::build_danger_solid(Button::new("Replace snapshot"), k).key("gallery/btn-danger-solid"));

    let states = row().w_full().gap(12.0).items_center().flex_wrap().children([
        ("Hover", State::Hover), ("Pressed", State::Pressed), ("Focus", State::Focus), ("Disabled", State::Disabled),
    ].map(|(label, state)| buttons::primary(label).state(state).build(k).key(format!("gallery/state-{label}"))));
    let btns = col().w_full().gap(12.0).child(btns).child(states);

    let notices = col().w_full().gap(8.0)
        .child(super::Banner::Info.row(k, false).key("gallery/status")
            .child(rune::icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
            .child(text("Balances updated today.").font(k.ty.ui).color(k.c.text_base)))
        .child(super::Banner::Warning.row(k, true).key("gallery/warning")
            .child(rune::icon(&icons::WARNING, 16.0).color(k.c.warning.fg).a11y_hidden())
            .child(text("This replaces the balances saved for today.").font(k.ty.ui).color(k.c.text_base).wrap().shrink()));

    ConfirmDialog::new(
        "gallery/confirm",
        "Delete this snapshot?",
        "The balances recorded on Nov 1, 2026 will be removed. This can't be undone.",
    )
    .open(g.confirm)
    .confirm("Delete snapshot", |s: &mut App, _: &mut Tx| s.gallery.confirm = false)
    .on_cancel(|s: &mut App, _: &mut Tx| s.gallery.confirm = false)
    .build(k, layer);

    header.over(page(
        k,
        crate::ui::Layout::new(s, cx),
        "gallery",
        [
            stats,
            section(k, "gallery/buttons", "Buttons", None, btns),
            notices,
            section(k, "gallery/money", "Amounts", None, money),
            section(k, "gallery/form", "Inputs", None, form),
            section(k, "gallery/charts", "Charts", None, charts),
            section(k, "gallery/book", "A book's marks", None, marks),
            section(k, "gallery/chips", "Tags", None, chips),
            empty,
        ],
    ))
}
