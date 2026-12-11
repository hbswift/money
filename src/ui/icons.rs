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
