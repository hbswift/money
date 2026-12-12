//! The app's icons: 16-point line glyphs drawn with `currentColor`, so `rune::icon(&X, 16.0)
//! .color(..)` tints them. Add new ones here so every screen shares one set.

use rune::Icon;

pub static OVERVIEW: Icon = Icon {
    name: "money-overview",
    view: 16.0,
    body: r#"<rect x="2.5" y="2.5" width="4.5" height="5" rx="1.2" stroke="currentColor" stroke-width="1.2" fill="none"/><rect x="9" y="2.5" width="4.5" height="3" rx="1.2" stroke="currentColor" stroke-width="1.2" fill="none"/><rect x="2.5" y="9.5" width="4.5" height="4" rx="1.2" stroke="currentColor" stroke-width="1.2" fill="none"/><rect x="9" y="7.5" width="4.5" height="6" rx="1.2" stroke="currentColor" stroke-width="1.2" fill="none"/>"#,
};

pub static NET_WORTH: Icon = Icon {
    name: "money-networth",
    view: 16.0,
    body: r#"<path d="M2.5 6.2L8 3L13.5 6.2" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M4 7.5V11.5M6.7 7.5V11.5M9.3 7.5V11.5M12 7.5V11.5M2.5 13H13.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" fill="none"/>"#,
};

pub static EXPENSES: Icon = Icon {
    name: "money-expenses",
    view: 16.0,
    body: r#"<path d="M4 2.5H12V13.5L10.5 12.5L9 13.5L8 12.5L7 13.5L5.5 12.5L4 13.5Z" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" fill="none"/><path d="M6 5.5H10M6 8H10" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#,
};

pub static PROJECTIONS: Icon = Icon {
    name: "money-projections",
    view: 16.0,
    body: r#"<path d="M2.5 13.5H13.5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/><path d="M3 11L6.5 7.5L8.5 9.5L13 5" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/><path d="M10.2 5H13V7.8" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round" fill="none"/>"#,
};

pub static SETTINGS: Icon = Icon {
    name: "money-settings",
    view: 16.0,
    body: r#"<path d="M3 5H13M3 11H13" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/><circle cx="6" cy="5" r="1.6" fill="currentColor"/><circle cx="10.5" cy="11" r="1.6" fill="currentColor"/>"#,
};

pub static PLUS: Icon = Icon {
    name: "money-plus",
    view: 16.0,
    body: r#"<path d="M8 3.5V12.5M3.5 8H12.5" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#,
};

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
line_icon!(UP_DOWN, "money-updown", r#"<path d="m5 6.2 3-3 3 3M5 9.8l3 3 3-3"/>"#);
line_icon!(CHECK, "money-check", r#"<path d="m3.5 8.5 3 3 6-7"/>"#);
line_icon!(FOLDER, "money-folder", r#"<path d="M2 4.5A1.5 1.5 0 0 1 3.5 3h2.6l1.4 1.6h5A1.5 1.5 0 0 1 14 6.1v5.4a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 2 11.5z"/>"#);
line_icon!(FILE, "money-file", r#"<path d="M4 2h5l3 3v9H4zM9 2v3h3"/>"#);
line_icon!(TRASH, "money-trash", r#"<path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5M6.8 7v3.5M9.2 7v3.5"/>"#);
line_icon!(IMPORT, "money-import", r#"<path d="M8 2.5v7M5 7l3 3 3-3M2.5 10.5v2a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1v-2"/>"#);
line_icon!(X_CIRCLE, "money-xc", r#"<circle cx="8" cy="8" r="6"/><path d="m5.8 5.8 4.4 4.4M10.2 5.8l-4.4 4.4"/>"#);
line_icon!(OK_CIRCLE, "money-okc", r#"<circle cx="8" cy="8" r="6"/><path d="m5.3 8.3 1.9 1.9 3.6-4.2"/>"#);
line_icon!(CHEVRON_RIGHT, "money-right", r#"<path d="m6 3.5 4.5 4.5L6 12.5"/>"#);
line_icon!(PAY, "money-pay", r#"<rect x="2" y="4" width="12" height="8.5" rx="1.6"/><circle cx="8" cy="8.25" r="1.9"/><path d="M4.4 6.3v.1M11.6 10.1v.1"/>"#);
line_icon!(RETIRE, "money-retire", r#"<circle cx="8" cy="5.2" r="2.7"/><path d="M8 7.9v5.6M3 13.5h10M5 10.6c1-.9 2-.9 3 0s2 .9 3 0"/>"#);
line_icon!(LOCK, "money-lock", r#"<rect x="3.5" y="7" width="9" height="6.5" rx="1.5"/><path d="M5.5 7V5.2a2.5 2.5 0 0 1 5 0V7"/>"#);
line_icon!(REFRESH, "money-refresh", r#"<path d="M13 8a5 5 0 0 1-9.2 2.7M3 8a5 5 0 0 1 9.2-2.7M12.6 2.8v2.7H9.9M3.4 13.2v-2.7h2.7"/>"#);
line_icon!(CHEVRON_LEFT, "money-left", r#"<path d="M10 3.5 5.5 8l4.5 4.5"/>"#);
line_icon!(CHEVRON_DOWN, "money-chev", r#"<path d="m4.5 6.5 3.5 3.5 3.5-3.5"/>"#);
line_icon!(MINUS, "money-minus", r#"<path d="M3.5 8h9"/>"#);
line_icon!(SIDEBAR, "money-sidebar", r#"<rect x="2" y="3" width="12" height="10" rx="2"/><path d="M6 3v10"/>"#);
line_icon!(DOTS, "money-dots", r#"<circle cx="3.5" cy="8" r=".9"/><circle cx="8" cy="8" r=".9"/><circle cx="12.5" cy="8" r=".9"/>"#);
