//! The app's icons: 16-point line glyphs drawn with `currentColor`, so `rune::icon(&X, 16.0)
//! .color(..)` tints them. Add new ones here so every screen shares one set.

use rune::Icon;

/// Outlines share a 24-point grid at a lighter weight than the small control glyphs.
macro_rules! outline {
    ($id:ident, $body:literal) => {
        pub static $id: Icon = Icon {
            name: concat!("money-", stringify!($id)),
            view: 24.0,
            body: concat!(r#"<g fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">"#, $body, "</g>"),
        };
    };
}

outline!(OVERVIEW, r#"<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>"#);
outline!(NET_WORTH, r#"<path d="M2.5 8 12 2.8 21.5 8H2.5ZM5 10.5v7m4.7-7v7m4.6-7v7m4.7-7v7M2.5 20.5h19"/>"#);
outline!(EXPENSES, r#"<path d="M4.5 3h15v18l-3.8-2-3.7 2-3.7-2-3.8 2zM8 7.5h8M8 11h8M8 14.5h5"/>"#);
outline!(PROJECTIONS, r#"<path d="m2 18 7.5-8 4.5 4.5L22 5M15 5h7v7"/>"#);
outline!(CALENDAR, r#"<rect x="3" y="5" width="18" height="16" rx="3"/><path d="M7.5 3v4m9-4v4M3 10h18m-13 4h.2m4 0h.2m4 0h.2M8 17h.2m4 0h.2"/>"#);
outline!(SLIDERS, r#"<path d="M3 7h3m5 0h10M3 17h10m5 0h3"/><circle cx="8.5" cy="7" r="2.5"/><circle cx="15.5" cy="17" r="2.5"/>"#);
outline!(SEARCH, r#"<circle cx="10.5" cy="10.5" r="7.5"/><path d="m16 16 5 5"/>"#);
outline!(SETTINGS, r#"<path d="m10 2-.6 2.2-2 .9-2.1-1.2-2.7 3 1.3 2-.7 2-2 .7v2.5l2.3.7.9 2-1 2 2.9 2.4 1.9-1.4 2 .7.7 2h3.3l.7-2 2-.9 2 1 2.6-3-1.2-1.8.7-2 2-.8v-3l-2.2-.6-.9-2 1-2-3-2.5-2 1.4-2-.7-.7-1.6z"/><circle cx="12" cy="12" r="3.6"/>"#);
outline!(RETIRE, r#"<path d="M2 16h20M5 20h14M6.5 16a5.5 5.5 0 0 1 11 0M12 3v3M4.5 5.7l2.1 2.2m12.9-2.2-2.1 2.2M2 11l2.2.7m17.8-.7-2.2.7"/>"#);
outline!(SIDEBAR, r#"<rect x="2" y="3.5" width="20" height="17" rx="3"/><path d="M9 3.5v17M5.3 7h.6m-.6 3h.6"/>"#);
outline!(PERSON, r#"<circle cx="12" cy="7.2" r="4.6"/><path d="M3.5 21c.4-4.7 3.4-7.1 8.5-7.1s8.1 2.4 8.5 7.1z"/>"#);
outline!(PAY, r#"<rect x="2" y="5" width="20" height="14" rx="3"/><circle cx="12" cy="12" r="3.2"/><path d="M5.5 12h.2m12.6 0h.2"/>"#);

pub static PLUS: Icon = Icon {
    name: "money-plus",
    view: 16.0,
    body: r#"<path d="M8 2.5V13.5M2.5 8H13.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
};

outline!(RESET_VALUE, r#"<path d="m8 3-5 5 5 5M3 8h11.5a6 6 0 1 1 0 12H10"/>"#);
outline!(RISE, r#"<path d="M4 20 20 4M5 4h15v15"/>"#);
outline!(FALL, r#"<path d="M4 4l16 16M5 20h15V5"/>"#);
outline!(COINS, r#"<ellipse cx="9.5" cy="6" rx="7" ry="3"/><path d="M2.5 6v9c0 1.6 3 3 7 3M2.5 10.5c0 1.7 3 3 6.5 3m7.5-7.5v2"/><circle cx="16.5" cy="15.5" r="5.5"/>"#);
outline!(CARD, r#"<rect x="2" y="4.5" width="20" height="15" rx="3"/><path d="M2 9h20M5.5 15h5"/>"#);
outline!(CAR, r#"<path d="m4 11 2.1-5c.3-.6.9-1 1.6-1h8.6c.7 0 1.3.4 1.6 1l2.1 5m-18 0h20M3.5 18v-5a2 2 0 0 1 2-2h13a2 2 0 0 1 2 2v5zM6 18v2m12-2v2M6 14.5h2m8 0h2"/>"#);
outline!(TRAIN, r#"<rect x="5" y="2" width="14" height="17" rx="4"/><path d="M5 11h14M12 2v9M8.5 15h.25m6.5 0h.25M9 19l-3 3m9-3 3 3"/>"#);
outline!(CART, r#"<path d="M1 3h3l3.2 12h11.6l2.7-9H5M10 19.5a1 1 0 1 1-2 0 1 1 0 0 1 2 0Zm9 0a1 1 0 1 1-2 0 1 1 0 0 1 2 0Z"/>"#);
outline!(FLAME, r#"<path d="M12 2c.4 5.4-1.5 8-3 9.6L7 8c-1.6 2.6-3.2 4.4-3.2 7a8.2 7.2 0 0 0 16.4 0C20.2 9.6 16 5 12 2Z"/>"#);
outline!(CLOUD, r#"<path d="M6.75 18.5h10.6A4.85 4.85 0 0 0 18.2 9a6.4 6.4 0 0 0-12.4 0 4.85 4.85 0 0 0 .95 9.5Z"/>"#);
outline!(MUSIC, r#"<path d="M8 17.5V5l11-2v12M8 9l11-2"/><g fill="currentColor"><ellipse cx="5.3" cy="17.8" rx="2.7" ry="2.2"/><ellipse cx="16.3" cy="15" rx="2.7" ry="2.2"/></g>"#);
outline!(BOLT, r#"<path d="M14 2 4 14h7l-1 8 10-12h-7z"/>"#);
outline!(DROP, r#"<path d="M12 2S4.5 10 4.5 14a7.5 7.5 0 0 0 15 0C19.5 10 12 2 12 2Z"/>"#);
outline!(SHIELD, r#"<path d="M12 2 3.5 5v6c0 5 3.5 8 8.5 11 5-3 8.5-6 8.5-11V5zM8 11.5l3 3 5-5"/>"#);
outline!(WIFI, r#"<path d="M2 8a16 16 0 0 1 20 0M5.5 12a10 10 0 0 1 13 0M9 16a4.5 4.5 0 0 1 6 0M12 19h.01"/>"#);
outline!(HEART, r#"<path d="M12 21 3.5 12A5.5 5.5 0 0 1 12 5a5.5 5.5 0 0 1 8.5 7Z"/>"#);

pub static ARROW_UP: Icon = Icon {
    name: "money-arrow-up",
    view: 16.0,
    body: r#"<path d="M8 12.5V3.5M4.5 7L8 3.5L11.5 7" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static ARROW_DOWN: Icon = Icon {
    name: "money-arrow-down",
    view: 16.0,
    body: r#"<path d="M8 3.5V12.5M4.5 9L8 12.5L11.5 9" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static ARROW_RIGHT: Icon = Icon {
    name: "money-arrow-right",
    view: 16.0,
    body: r#"<path d="M3.5 8H12.5M9 4.5L12.5 8L9 11.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static WARNING: Icon = Icon {
    name: "money-warning",
    view: 16.0,
    body: r#"<path d="M8 2.5L14 13H2Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/><path d="M8 6.5V9.2" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><circle cx="8" cy="11" r="0.8" fill="currentColor"/>"#,
};

/// Line glyph helper: the mock's 1.4-point strokes, round caps and joins.
macro_rules! line_icon {
    ($id:ident, $name:literal, $body:literal) => {
        pub static $id: Icon = Icon {
            name: $name,
            view: 16.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>"
            ),
        };
    };
}

line_icon!(BOOK, "money-book", r#"<path d="M3.5 2.5h7.5a1.5 1.5 0 0 1 1.5 1.5v9.5H5a1.5 1.5 0 0 1-1.5-1.5zM3.5 12a1.5 1.5 0 0 1 1.5-1.5h7.5M6.5 5.5h3.5"/>"#);
// The other five a book's tile can show (`model::BookIcon`, `ui::book::glyph`); BOOK is the first.
line_icon!(BOOK_HOUSE, "money-book-house", r#"<path d="M2.5 7.6 8 2.9l5.5 4.7M4 6.7V13h8V6.7M6.8 13V9.6h2.4V13"/>"#);
line_icon!(BOOK_BRIEFCASE, "money-book-briefcase", r#"<path d="M3.5 5.5h9a1 1 0 0 1 1 1v5.5a1 1 0 0 1-1 1h-9a1 1 0 0 1-1-1V6.5a1 1 0 0 1 1-1zM6 5.5V4a1 1 0 0 1 1-1h2a1 1 0 0 1 1 1v1.5M2.5 8.8h11"/>"#);
// The eye is a dot a little heavier than the line, as drawn.
line_icon!(BOOK_PIGGY_BANK, "money-book-piggy-bank", r#"<path d="M2.8 8.6c0-2.1 2-3.7 4.6-3.7h1.3c.6 0 1.2.1 1.7.3l1.6-1v1.9c.6.5 1 1.1 1.2 1.7h.8v2.3h-1c-.3.6-.8 1.1-1.4 1.5v1.5H9.8v-.9H6.6v.9H4.8v-1.6c-1.2-.7-2-1.7-2-2.9zM6.6 6.9h2.2"/><path d="M10.9 7.8h.01" stroke-width="1.75"/>"#);
line_icon!(BOOK_SPROUT, "money-book-sprout", r#"<path d="M8 13.5V7.4M8 9.8c-2.9 0-4.5-1.4-4.5-3.8 2.9 0 4.5 1.4 4.5 3.8zM8 7.4c0-2.4 1.6-3.9 4.5-3.9 0 2.5-1.6 3.9-4.5 3.9zM5.5 13.5h5"/>"#);
line_icon!(BOOK_STAR, "money-book-star", r#"<path d="M8 2.7 9.47 6.28l3.86.29-2.95 2.5.91 3.76L8 10.8l-3.29 2.03.91-3.76-2.95-2.5 3.86-.29z"/>"#);
line_icon!(UP_DOWN, "money-updown", r#"<path d="m5 6.2 3-3 3 3M5 9.8l3 3 3-3"/>"#);
line_icon!(CHECK, "money-check", r#"<path d="m3.5 8.5 3 3 6-7"/>"#);
line_icon!(FOLDER, "money-folder", r#"<path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h2.6l1.4 1.6h5A1.5 1.5 0 0 1 14 6.1v5.4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5z"/>"#);
line_icon!(FILE, "money-file", r#"<path d="M4 2h5l3 3v9H4zM9 2v3h3"/>"#);
line_icon!(TRASH, "money-trash", r#"<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5M6.8 7v3.5M9.2 7v3.5"/>"#);
line_icon!(IMPORT, "money-import", r#"<path d="M8 2.5v7M5 7l3 3 3-3M2.5 10.5v2a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1v-2"/>"#);
line_icon!(X_CIRCLE, "money-xc", r#"<circle cx="8" cy="8" r="6"/><path d="m5.8 5.8 4.4 4.4M10.2 5.8l-4.4 4.4"/>"#);
line_icon!(OK_CIRCLE, "money-okc", r#"<circle cx="8" cy="8" r="6"/><path d="m5.3 8.3 1.9 1.9 3.6-4.2"/>"#);
line_icon!(CHEVRON_RIGHT, "money-right", r#"<path d="m6 3.5 4.5 4.5L6 12.5"/>"#);
line_icon!(LOCK, "money-lock", r#"<rect x="3.5" y="7" width="9" height="6.5" rx="1.5"/><path d="M5.5 7V5.2a2.5 2.5 0 0 1 5 0V7"/>"#);
line_icon!(REFRESH, "money-refresh", r#"<path d="M13 8a5 5 0 0 1-9.2 2.7M3 8a5 5 0 0 1 9.2-2.7M12.6 2.8v2.7H9.9M3.4 13.2v-2.7h2.7"/>"#);
line_icon!(CHEVRON_LEFT, "money-left", r#"<path d="M10 3.5 5.5 8l4.5 4.5"/>"#);
line_icon!(CHEVRON_UP, "money-up-chev", r#"<path d="m4.5 9.5 3.5-3.5 3.5 3.5"/>"#);
outline!(BARS, r#"<path d="M3 20v-6m6 6V8m6 12v-9m6 9V3"/>"#);
line_icon!(CHEVRON_DOWN, "money-chev", r#"<path d="m4.5 6.5 3.5 3.5 3.5-3.5"/>"#);
line_icon!(MINUS, "money-minus", r#"<path d="M3.5 8h9"/>"#);
line_icon!(DOTS, "money-dots", r#"<circle cx="3.5" cy="8" r=".9"/><circle cx="8" cy="8" r=".9"/><circle cx="12.5" cy="8" r=".9"/>"#);

/// "i" in a circle: more about this setting (`ui::info`).
pub static INFO: Icon = Icon {
    name: "money-info",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="5.6" stroke="currentColor" stroke-width="1.2" fill="none"/><path d="M8 7.4V10.9" stroke="currentColor" stroke-width="1.4" stroke-linecap="round"/><circle cx="8" cy="5.2" r="0.85" fill="currentColor"/>"#,
};

/// A small "x": takes a chip away (`ui::chip`).
pub static CLOSE_SMALL: Icon = Icon {
    name: "money-close-small",
    view: 10.0,
    body: r#"<path d="M2.5 2.5L7.5 7.5M7.5 2.5L2.5 7.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
};
outline!(RESTART, r#"<path d="M20 9A8 8 0 1 0 11 20M20 3v6h-6"/>"#);
outline!(EXTERNAL, r#"<path d="M8 5H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3M14 3h7v7M21 3 10 14"/>"#);
outline!(EXCHANGE, r#"<path d="M4 8h16l-4-4M20 16H4l4 4"/>"#);
outline!(COPY, r#"<rect x="8" y="8" width="12" height="13" rx="2"/><path d="M5 16H4a1 1 0 0 1-1-1V5a2 2 0 0 1 2-2h10a1 1 0 0 1 1 1v1"/>"#);
outline!(TABLE, r#"<rect x="3" y="4" width="18" height="16" rx="3"/><path d="M3 9h18M3 14.5h18M10 9v11"/>"#);
outline!(SHOP, r#"<path d="M3 10l2-6h14l2 6a3 3 0 0 1-6 0 3 3 0 0 1-6 0 3 3 0 0 1-6 0ZM5 13v7h14v-7M10 20v-4h4v4"/>"#);
outline!(EYE, r#"<path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7-10-7-10-7Z"/><circle cx="12" cy="12" r="3"/>"#);
outline!(PAPERCLIP, r#"<path d="m20.5 11.2-8.6 8.5a5.4 5.4 0 0 1-7.6-7.6l8.9-8.8a3.6 3.6 0 0 1 5.1 5.1l-8.7 8.6a1.8 1.8 0 0 1-2.6-2.5l7.9-7.8"/>"#);
outline!(EXPORT, r#"<path d="M12 15V3M7.5 7.5 12 3l4.5 4.5M4 13v5.5A2.5 2.5 0 0 0 6.5 21h11a2.5 2.5 0 0 0 2.5-2.5V13"/>"#);
outline!(EYE_OFF, r#"<path d="M10.6 5.1A10.6 10.6 0 0 1 12 5c6.4 0 10 7 10 7a18 18 0 0 1-3.2 4.3M6.7 6.7A17.8 17.8 0 0 0 2 12s3.6 7 10 7a10.2 10.2 0 0 0 5.3-1.5M9.9 9.9a3 3 0 0 0 4.2 4.2M3 3l18 18"/>"#);
line_icon!(ALERT_CIRCLE, "money-alert-circle", r#"<circle cx="8" cy="8" r="6"/><path d="M8 5v3.5M8 10.8h.01"/>"#);
