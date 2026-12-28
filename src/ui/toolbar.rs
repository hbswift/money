//! What a screen puts in the window's toolbar: its title, a subtitle, scope controls (a
//! year, a filter, a horizon) and its actions. The shell lays it out in the kit's `Toolbar`,
//! with the sidebar toggle first and the book switcher when the sidebar is hidden.

use rune::El;

/// A screen: its toolbar and its scrolling body.
pub struct Screen {
    pub bar: TopBar,
    pub body: El,
}

/// A screen's toolbar contents.
///
/// ```ignore
/// TopBar::new("Net worth").subtitle("as of Nov 1, 2026").action(add).action(update)
/// ```
pub struct TopBar {
    pub title: String,
    /// A return link on a detail page.
    pub back: Option<El>,
    /// An interactive subtitle such as the year on Expenses.
    pub context: Option<El>,
    /// Secondary context alongside the title, e.g. the snapshot count.
    pub subtitle: Option<String>,
    /// Controls that choose what the screen shows, after the title.
    pub scope: Vec<El>,
    /// Buttons at the toolbar's end; the screen's main action last.
    pub actions: Vec<El>,
    /// A fixed row under the toolbar, outside the scrolling page (a screen's view tabs and
    /// any view-level scope control), at every window size.
    pub row: Option<El>,
}

impl TopBar {
    pub fn new(title: impl Into<String>) -> TopBar {
        TopBar { title: title.into(), back: None, context: None, subtitle: None, scope: Vec::new(), actions: Vec::new(), row: None }
    }

    pub fn back(mut self, e: El) -> Self {
        self.back = Some(e.ml(super::buttons::BACK_EDGE).mr(-5.0));
        self
    }

    pub fn context(mut self, e: El) -> Self {
        self.context = Some(e);
        self
    }

    pub fn subtitle(mut self, s: impl Into<String>) -> Self {
        self.subtitle = Some(s.into());
        self
    }

    pub fn scope(mut self, e: El) -> Self {
        self.scope.push(e);
        self
    }

    pub fn action(mut self, e: El) -> Self {
        self.actions.push(e);
        self
    }

    /// A fixed row under the toolbar (30 pt for one line plus 6 pt below; grows if extra
    /// controls wrap), with the page's gutters and width limit.
    pub fn fixed_row(mut self, e: El) -> Self {
        self.row = Some(e);
        self
    }

    /// The screen with this toolbar over `body`.
    pub fn over(self, body: El) -> Screen {
        Screen { bar: self, body }
    }
}

/// The fixed row under a screen's toolbar: its view tabs at the leading edge and any
/// view-level scope control (a filter, a horizon) at the trailing edge. Extra controls
/// (such as a custom horizon stepper) wrap below without moving the tabs.
pub fn view_row(key: &str, tabs: El, scope: Option<El>) -> El {
    rune::row()
        .key(key.to_owned())
        .w_full()
        .min_h(30.0)
        .gap(8.0)
        .items_start()
        .justify_end()
        .flex_wrap()
        .child(rune::row().grow(1.0).child(tabs))
        .children(scope)
}
