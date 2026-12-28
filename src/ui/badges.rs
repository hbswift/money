//! Small visual landmarks shared by the account and bill lists. A mark is
//! decoration only. The account or category text always names the row.
use rune::{Color, El, Icon, icon, row};
use rune_kit::Kit;

use super::{icons as i, theme};
use crate::model::AccountCategory;

/// The same glyph, either on its own or on a colour wash.
#[derive(Clone, Copy)]
pub struct Mark(pub &'static Icon, pub Color);

impl Mark {
    pub fn glyph(self, size: f32) -> El {
        icon(self.0, size).color(self.1).a11y_hidden()
    }

    pub fn disc(self, size: f32) -> El {
        row().size(size, size).center().radius(size * 0.5).fill(self.1.alpha(0.115))
            .a11y_hidden().child(self.glyph(size * 0.55))
    }
}

pub fn account(k: &Kit, kind: AccountCategory, name: &str) -> Mark {
    use AccountCategory::*;
    let label = name.to_lowercase();
    let teal = theme::teal(k);
    let blue = theme::blue(k);
    let indigo = theme::pair(k, "#5964e4", "#a4adff");
    match kind {
        Cash if label.contains("saving") => Mark(&i::BOOK_PIGGY_BANK, teal),
        Cash => Mark(&i::NET_WORTH, blue),
        Investment => Mark(&i::PROJECTIONS, theme::violet(k)),
        Retirement if label.contains("ira") => Mark(&i::BOOK_SPROUT, teal),
        Retirement | Crypto => Mark(&i::COINS, theme::amber(k)),
        Property => Mark(&i::BOOK_HOUSE, indigo),
        Vehicle => Mark(&i::CAR, k.c.text_faint),
        Mortgage => Mark(&i::BOOK_HOUSE, blue),
        Loan if label.contains("auto") || label.contains("car ") => Mark(&i::CAR, indigo),
        Loan => Mark(&i::BOOK, theme::amber(k)),
        CreditCard => Mark(&i::CARD, teal),
        OtherLiability => Mark(&i::FILE, k.c.text_muted),
        OtherAsset => Mark(&i::BOOK_BRIEFCASE, blue),
    }
}

/// Category name to icon, ignoring case and surrounding spaces. Unknown categories keep the
/// general Expenses icon. Shared by the bill list and Spending's Flow view.
pub fn category_icon(category: &str) -> &'static Icon {
    match category.trim().to_ascii_lowercase().as_str() {
        "utilities" | "electricity" => &i::BOLT,
        "gas" => &i::FLAME,
        "water" => &i::DROP,
        "internet" | "phone" => &i::WIFI,
        "trash" => &i::TRASH,
        "housing" | "rent" => &i::BOOK_HOUSE,
        "insurance" => &i::SHIELD,
        "groceries" | "shopping" => &i::CART,
        "transport" | "transportation" => &i::CAR,
        "subscriptions" => &i::CLOUD,
        "health" => &i::HEART,
        _ => &i::EXPENSES,
    }
}

/// Categories can be renamed or created freely. Unknown categories keep
/// a neutral receipt. No logos, lookups or extra fields in a book.
pub fn bill(k: &Kit, category: &str, payee: &str) -> Mark {
    let blue = theme::blue(k);
    let teal = theme::teal(k);
    let icon = category_icon(category);
    match category.trim().to_ascii_lowercase().as_str() {
        "electricity" => Mark(icon, theme::amber(k)),
        "gas" => Mark(icon, theme::pair(k, "#df521d", "#ff9966")),
        "water" => Mark(icon, blue),
        "internet" | "phone" => Mark(icon, teal),
        "trash" => Mark(icon, k.c.text_muted),
        "housing" | "rent" => Mark(icon, blue),
        "insurance" => Mark(icon, theme::violet(k)),
        "groceries" | "shopping" => Mark(icon, theme::amber(k)),
        "transport" | "transportation" if payee.to_ascii_lowercase().contains("rail") =>
            Mark(&i::TRAIN, theme::pair(k, "#555de4", "#aaaaff")),
        "transport" | "transportation" => Mark(icon, theme::violet(k)),
        "subscriptions" => {
            let name = payee.to_lowercase();
            if name.contains("music") || name.contains("tunes") {
                Mark(&i::MUSIC, theme::pair(k, "#d93e7c", "#ff85b8"))
            } else { Mark(icon, blue) }
        }
        "health" => Mark(icon, theme::pair(k, "#df5073", "#ff99ac")),
        _ => Mark(icon, k.c.text_muted),
    }
}
