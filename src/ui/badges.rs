//! Small visual landmarks shared by the account and bill lists. A mark is
//! decoration only. The account or category text always names the row.
use rune::{Color, El, Icon, icon, row};
use rune_kit::Kit;

use super::icons as i;
use crate::model::AccountCategory;

/// The same glyph, either on its own or on a colour wash.
#[derive(Clone, Copy)]
pub struct Mark(pub &'static Icon, pub Color);

impl Mark {
    pub fn glyph(self, size: f32) -> El {
        icon(self.0, size).color(self.1).a11y_hidden()
    }

    pub fn disc(self, size: f32) -> El {
        row().size(size, size).center().radius(size * 0.5).fill(self.1.alpha(0.08))
            .a11y_hidden().child(self.glyph(if size >= 36.0 { 20.0 } else { 16.0 }))
    }
}

pub fn account(k: &Kit, kind: AccountCategory, name: &str) -> Mark {
    use AccountCategory::*;
    let label = name.to_lowercase();
    let glyph = match kind {
        Cash if label.contains("saving") => &i::BOOK_PIGGY_BANK,
        Cash => &i::NET_WORTH,
        Investment => &i::PROJECTIONS,
        Retirement if label.contains("ira") => &i::BOOK_SPROUT,
        Retirement | Crypto => &i::COINS,
        Property | Mortgage => &i::BOOK_HOUSE,
        Vehicle => &i::CAR,
        Loan if label.contains("auto") || label.contains("car ") => &i::CAR,
        Loan => &i::BOOK,
        CreditCard => &i::CARD,
        OtherLiability => &i::FILE,
        OtherAsset => &i::BOOK_BRIEFCASE,
    };
    Mark(glyph, k.c.icon_muted)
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
    let glyph = match category.trim().to_ascii_lowercase().as_str() {
        "transport" | "transportation" if payee.to_ascii_lowercase().contains("rail") => &i::TRAIN,
        "subscriptions" => {
            let name = payee.to_ascii_lowercase();
            if name.contains("music") || name.contains("tunes") { &i::MUSIC } else { &i::CLOUD }
        }
        _ => category_icon(category),
    };
    Mark(glyph, k.c.icon_muted)
}
