//! Spending › Review unusual purchases (issue #38): the larger bills and possible duplicates of
//! Spending's period, with the chosen one's card beside them.
//!
//! The review is `model::unusual`; the card is `unusual_detail.rs`, its chart
//! `unusual_chart.rs`, the buttons' work `unusual_actions.rs`.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Cx, El, ScrollSpec, Tx, col, row, text};
use rune_kit::{Kit, SegmentedControl};

use super::recurring::{date_words, status_line};
use super::summary::{bill_category_summary, category_label};
use super::spending::{ROW_GAP, SCOPES};
use super::unusual_actions::{From, Page, Said};
use super::{VIEWS, period, unusual_detail, view_row};
use crate::app::App;
use crate::instant::{PickNow, switching};
use crate::model::book::{count_word, plural};
use crate::model::expenses::Scope;
use crate::model::payees;
use crate::model::periods::{Choice, range_words};
use crate::model::unusual::{Finding, Reason, Review};
use crate::ui::layout::text_width;
use crate::ui::{EmptyState, Layout, MoneyText, Screen, TopBar, badges, buttons, describe_row, icons, page_gapped, theme};

/// Spending's button.
pub const OPEN: &str = "expenses/unusual/open";
/// The one in the line after an import.
pub const AFTER_IMPORT: &str = "import/post-banner/unusual";
const ASK: &str = "Review unusual purchases";
const ROW_H: f32 = 84.0;

/// Review unusual purchases: nothing is worked out until it is pressed.
fn open_button(k: &Kit, words: &str, from: From) -> El {
    buttons::section_action(words).on_press(switching(move |s: &mut App, tx: &mut Tx| s.open_unusual(from, tx))).build(k).label(ASK).key(OPEN)
}

/// The same after an import, in its line.
pub fn after_import_button(k: &Kit) -> El {
    buttons::section_action(ASK).on_press(switching(|s: &mut App, tx: &mut Tx| s.open_unusual(From::Import, tx))).build(k).key(AFTER_IMPORT)
}

/// The button in the view row, where there is room for it.
pub fn wide_button(k: &Kit, layout: Layout) -> Option<El> {
    in_view_row(k, layout.width).then(|| open_button(k, ASK, From::Button))
}

/// The button over what is under the charts, in a window too narrow to have it in the view row.
pub fn narrow_button(k: &Kit, layout: Layout) -> Option<El> {
    (!in_view_row(k, layout.width)).then(|| open_button(k, "Unusual purchases", From::List))
}

/// Whether Spending's button fits between the tabs and the scope in a view row `width` wide. In
/// a narrower window it is over the bill list.
fn in_view_row(k: &Kit, width: f32) -> bool {
    let button = text_width(ASK, k.ty.ui_medium) + 24.0;
    theme::segments_width(k, &VIEWS) + theme::segments_width(k, &SCOPES) + button + 2.0 * ROW_GAP <= width
}

pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>, add: El) -> Screen {
    period::dates_dialog(s, k, layer);
    let layout = Layout::new(s, cx);
    let manage = buttons::secondary("Categories").icon(&icons::SLIDERS)
        .on_press(|s: &mut App, _: &mut Tx| s.open_categories()).build(k).key("expenses/manage-categories");
    let back = buttons::back(k, "Spending", switching(App::close_unusual)).label("Back to Spending").key("expenses/unusual/back").mr(buttons::BACK_END);
    let mut header = TopBar::new("Expenses");
    if !s.data.bills.is_empty() {
        header = header.context(period::picker(s, k, layer));
    }
    let header = header.action(manage).action(add).fixed_row(view_row(s, k, Some(back)));
    let review = s.unusual_review();
    let ui = &s.expenses.unusual;
    let list = ui.list(&review);
    let width = layout.width;
    let mut sections: Vec<El> = s.expenses.status.as_ref().filter(|st| !st.skipped).map(|st| status_line(k, st)).into_iter().collect();
    sections.extend(period::outside_line(s, k));
    sections.extend(imported_outside(s, k));
    sections.extend(ui.said.iter().map(|said| said_line(k, said)));
    sections.push(heading(s, k, &review, width));
    let beside = width >= 833.0;
    let gap = if beside { layout.gap() } else { 16.0 };
    let hidden = (ui.page == Page::Reviewed).then(|| hidden_payees(s, k)).flatten();
    if list.is_empty() {
        sections.push(empty(s, k, &review));
        sections.extend(notes(k, &review, ui.page).or(hidden));
    } else {
        let main = if beside { ((width - gap) * 0.41).round() } else { width };
        let side = if beside { width - gap - main } else { width };
        let (under, last) = if beside { (hidden, None) } else { (None, hidden) };
        let listed = col().key("expenses/unusual/listed").gap(12.0).w(main).child(rows(s, k, &review, beside, layout)).children(notes(k, &review, ui.page)).children(under.map(|h| h.mt(12.0)));
        let card = ui.selected(&review).map(|f| unusual_detail::card(s, k, f, side, layout));
        if beside {
            sections.push(row().key("expenses/unusual/body").w_full().gap(gap).items_start().child(listed).children(card.map(|c| c.w(side))));
        } else {
            sections.push(listed);
            sections.extend(card);
            sections.extend(last);
        }
    }
    if layout.wide() {
        return header.over(layout.page(k, "expenses", layout.gap(), sections));
    }
    header.over(page_gapped(k, layout, "expenses", gap, sections))
}

/// After an import: how many of its bills Spending's period leaves out, and a way to see them.
fn imported_outside(s: &App, k: &Kit) -> Option<El> {
    let (n, of, dates) = s.unusual_import_outside()?;
    let bills = match (n, of) {
        (_, 1) => "The bill you just imported is".to_owned(),
        (1, _) => format!("1 of the {of} bills you just imported is"),
        _ if n == of => format!("The {of} bills you just imported are"),
        _ => format!("{n} of the {of} bills you just imported are"),
    };
    let words = format!("{bills} dated outside this period.");
    let show = buttons::section_action(format!("Show {}", range_words(dates))).on_press(switching(move |s: &mut App, _: &mut Tx| s.set_spending_period(Choice::Dates(dates)))).build(k);
    Some(row().key("expenses/unusual/imported").w_full().gap(8.0).items_center().role("status")
        .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
        .child(show.key("expenses/unusual/imported-dates")))
}

fn said_line(k: &Kit, said: &Said) -> El {
    let undo = said.undo.is_some().then(|| buttons::section_action("Undo").on_press(|s: &mut App, _: &mut Tx| s.undo_unusual()).build(k).key("expenses/unusual/undo"));
    row().key("expenses/unusual/said").w_full().gap(8.0).items_center().role("status")
        .child(text(said.words.clone()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0))
        .children(undo)
        .child(buttons::section_action("Dismiss").on_press(|s: &mut App, _: &mut Tx| s.expenses.unusual.said = None).build(k).key("expenses/unusual/said-dismiss"))
}

/// The title, the two lists with how many each has, and what is checked.
fn heading(s: &App, k: &Kit, review: &Review, width: f32) -> El {
    let labels = [format!("To review \u{b7} {}", review.to_review.len() + review.more), format!("Reviewed \u{b7} {}", review.reviewed.len())];
    let labels = labels.each_ref().map(String::as_str);
    let switch = SegmentedControl::new(&labels, Some(usize::from(s.expenses.unusual.page == Page::Reviewed)))
        .label("Show")
        .width(Some(theme::segments_width(k, &labels)))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| s.set_unusual_page(if i == 1 { Page::Reviewed } else { Page::ToReview }))
        .build(&theme::segments(k))
        .key("expenses/unusual/page");
    let ui = &s.expenses;
    let filtered = ui.scope == Scope::Utilities || ui.tags.is_active() || ui.category.is_some() || ui.payee.is_some() || ui.linked_only || [&ui.search, &ui.payee_search].iter().any(|t| !t.text.trim().is_empty());
    let all = if filtered { " Every bill in the period is checked, whatever Spending is filtered to." } else { "" };
    let words = format!("Larger purchases and possible duplicates. All of them already count in spending.{all}");
    col().key("expenses/unusual/head").w_full().gap(4.0)
        .child(row().w_full().gap(12.0).items_center()
            .child(text("Unusual purchases").font(if width < 682.0 { theme::TOOLBAR_TITLE } else { theme::PAGE_TITLE }).color(k.c.text_base).role("heading").single_line().grow(1.0))
            .child(switch))
        .child(text(words).font(k.ty.ui).color(k.c.text_muted).wrap())
}

/// Why it is listed. While amounts are hidden, only what it was compared with.
pub(super) fn reason_words(s: &App, f: &Finding) -> String {
    match f.reason {
        Reason::Twice => {
            let first = f.bills.first().and_then(|b| s.data.bill(*b)).map_or(f.date, |b| b.date);
            let count = count_word(f.bills.len());
            match first.days_until(f.date) {
                0 => format!("{count} charges on the same day"),
                1 => format!("{count} charges a day apart"),
                n => format!("{count} charges {n} days apart"),
            }
        }
        Reason::Payee if s.hide_amounts => "Compared with its earlier bills".into(),
        Reason::Payee => "Larger than usual".into(),
        Reason::Category(c) if s.hide_amounts => format!("Compared with {}", category_label(&s.data, c)),
        Reason::Category(c) => format!("Large for {}", category_label(&s.data, c)),
        Reason::Recurring { .. } if s.hide_amounts => "Recurring charge".into(),
        Reason::Recurring { .. } => "Recurring charge went up".into(),
    }
}

fn finding_row(s: &App, k: &Kit, f: &Finding, (on, last, beside): (bool, bool, bool)) -> El {
    let inks = if on { theme::selected_inks(k) } else { k.clone() };
    let bill = f.bill();
    let name = s.unusual_name(f);
    let accent = if on { k.c.text_accent } else { inks.c.text_muted };
    let (category, summary) = s.data.bill(bill).map(|b| (category_label(&s.data, b.category), bill_category_summary(&s.data, b))).unwrap_or_default();
    let mark = badges::Mark(badges::bill(k, &category, &name).0, if on { k.c.text_accent } else { k.c.icon_muted });
    let line = |words: String, style, ink| text(words.clone()).font(style).color(ink).single_line().truncate().help_when_truncated(words);
    let under = format!("{}  \u{b7}  {summary}", date_words(f.date, s.today));
    let body = col().grow(1.0).w(0.0).min_w(0.0).gap(4.0)
        .child(row().w_full().gap(12.0).items_center()
            .child(line(name.clone(), k.ty.ui_medium, k.c.text_base).grow(1.0).w(0.0).min_w(0.0))
            .child(MoneyText::new(f.amount, s.money_fmt()).compact_if_huge().style(k.ty.ui_medium).build(&inks)))
        .child(line(under, k.ty.small, inks.c.text_muted))
        .child(line(reason_words(s, f), k.ty.small, accent));
    let card = row().key(format!("expenses/unusual/row-{bill}")).w_full().h(ROW_H).px(12.0).gap(12.0).items_center()
        .role("button").a11y_selected(on).focusable(true).press_on_return().cursor(rune::Cursor::Pointer)
        .label(format!("Details of {name}"))
        .on_press(move |s: &mut App, tx: &mut Tx| {
            s.expenses.unusual.chosen = Some(bill);
            // Its card is under the list: brought into view. Beside it, nothing moves.
            if !beside {
                tx.scroll_into_view_in("expenses/page", "expenses/unusual/card");
            }
        })
        .child(row().size(40.0, 40.0).center().radius(k.radius.md).fill(mark.1.alpha(0.08)).a11y_hidden().child(mark.glyph(20.0)))
        .child(body);
    let card = if on { card.fill(theme::selected(k)).radius(k.radius.lg) } else { card.hover_fill(k.c.hover).press_fill(k.c.pressed) };
    theme::row_rule(k, k.focus_ring(describe_row(card), 2.0, -2.0), last || on)
}

/// The list, as tall as leaves the card beside it in view; more than that scrolls.
fn rows(s: &App, k: &Kit, review: &Rc<Review>, beside: bool, layout: Layout) -> El {
    let ui = &s.expenses.unusual;
    let list = ui.list(review);
    let n = list.len();
    let chosen = ui.selected(review).map(Finding::bill);
    let fits = if beside { ((layout.height - 268.0) / ROW_H).max(4.0) as usize } else { 4 };
    let label = if ui.page == Page::Reviewed { "Reviewed" } else { "To review" };
    if n <= fits {
        return col().key("expenses/unusual/list").w_full().role("list").label(label)
            .children(list.iter().enumerate().map(|(i, f)| finding_row(s, k, f, (chosen == Some(f.bill()), i + 1 == n, beside))));
    }
    let (keys, all, kit, page) = (review.clone(), review.clone(), k.clone(), ui.page);
    let of = move |r: &Review, i: usize| if page == Page::Reviewed { r.reviewed[i].clone() } else { r.to_review[i].clone() };
    let rows = col().key("expenses/unusual/list").w_full().role("list").label(label).growth(rune::GrowthSpec::default())
        .virtual_rows(n, ROW_H,
            move |_: &App, i| Cow::Owned(format!("expenses/unusual/row-{}", of(&keys, i).bill())),
            move |s: &App, i| {
                let f = of(&all, i);
                finding_row(s, &kit, &f, (chosen == Some(f.bill()), i + 1 == n, beside))
            });
    // Half a row says there is more.
    k.scroll_bar(col().key("expenses/unusual/scroll").w_full().h((fits as f32 - 0.5) * ROW_H).scroll(ScrollSpec::default()).child(rows))
}

/// What the list doesn't say: what it leaves out, and how bills are compared.
fn notes(k: &Kit, review: &Review, page: Page) -> Option<El> {
    if page == Page::Reviewed || review.bills == 0 {
        return None;
    }
    let mut all = Vec::new();
    if review.more > 0 {
        let n = review.to_review.len();
        all.push(format!("These {n} are the furthest from usual. {} more {} up as you settle them.", review.more, if review.more == 1 { "comes" } else { "come" }));
    }
    if review.compared > 0 {
        all.push("Each bill is compared with earlier ones from the same payee, or in its category when the payee has too few.".to_owned());
    }
    if review.uncompared > 0 && (review.compared > 0 || !review.to_review.is_empty()) {
        all.push(format!("{} {} too few earlier ones to compare with.", plural(review.uncompared, "bill"), if review.uncompared == 1 { "has" } else { "have" }));
    }
    if review.hidden > 0 {
        all.push(format!("Bills from {} you hid aren\u{2019}t listed. Show them again under Reviewed.", plural(review.hidden, "payee")));
    }
    (!all.is_empty()).then(|| col().key("expenses/unusual/notes").w_full().gap(4.0)
        .children(all.into_iter().map(|w| text(w).font(k.ty.small).color(k.c.text_muted).wrap())))
}

fn hidden_payees(s: &App, k: &Kit) -> Option<El> {
    let hidden = &s.data.unusual.hidden;
    if hidden.is_empty() {
        return None;
    }
    let mut list = col().key("expenses/unusual/hidden").w_full().role("list").label("Hidden payees");
    for (i, h) in hidden.iter().enumerate() {
        let key = format!("expenses/unusual/show-{}", payees::key(&h.payee));
        let name = h.payee.clone();
        let show = {
            let name = name.clone();
            buttons::row_edit("Show again").on_press(move |s: &mut App, _: &mut Tx| s.show_unusual_payee(&name)).build(k)
                .label(format!("Show {} again", h.payee)).key(key)
        };
        list = list.child(theme::row_rule(k, row().w_full().h(48.0).gap(12.0).items_center().role("listitem")
            .child(text(name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(name).grow(1.0).w(0.0).min_w(0.0))
            .child(show), i + 1 == hidden.len()));
    }
    Some(col().key("expenses/unusual/hidden-payees").w_full().gap(8.0)
        .child(text("Hidden payees").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(text("Their bills are never listed here. They count in spending as ever.").font(k.ty.ui).color(k.c.text_muted).wrap())
        .child(list))
}

fn empty(s: &App, k: &Kit, review: &Review) -> El {
    let w = s.data.window(s.expenses.choice(s.today), s.today);
    let key = "expenses/unusual/empty";
    if s.data.bills.is_empty() {
        return EmptyState::new("No bills yet", "Enter a date, category and amount, or import bills from a CSV file.")
            .icon(&icons::EXPENSES)
            .before_edit_action("expenses/import-csv", "Import CSV", |s: &mut App, _: &mut Tx| s.open_csv_import(false))
            .action("expenses/empty-add", "Add bill", |s: &mut App, tx: &mut Tx| s.open_add_bill_focused(tx))
            .build(k).key(key);
    }
    if review.bills == 0 {
        return period::no_bills(s, k, &w);
    }
    let within = w.in_words();
    let state = |title: &str, words: String| EmptyState::new(title, words).icon(&icons::SEARCH).short();
    if s.expenses.unusual.page == Page::Reviewed {
        return state("Nothing reviewed", format!("Nothing {within} is marked Looks right.")).build(k).key(key);
    }
    if !review.reviewed.is_empty() {
        let n = review.reviewed.len();
        let words = if n == 1 { format!("The one listed {within} looks right to you.") } else { format!("All {n} listed {within} look right to you.") };
        return state("All reviewed", words)
            .before_action("expenses/unusual/show-reviewed", "Show reviewed", switching(|s: &mut App, _: &mut Tx| s.set_unusual_page(Page::Reviewed)))
            .build(k).key(key);
    }
    if review.compared + review.uncompared == 0 {
        let words = if review.bills == 1 {
            format!("The one bill {within} is a refund, was given back, pays a debt or is from a payee you hid. It isn\u{2019}t compared with earlier ones.")
        } else {
            format!("The bills {within} are refunds, were given back, pay a debt or are from payees you hid. Those aren\u{2019}t compared with earlier ones.")
        };
        return state("Nothing to compare", words).build(k).key(key);
    }
    if review.compared == 0 {
        let could = if review.bills == 1 { format!("The one bill {within} couldn\u{2019}t be compared.") } else { format!("None of the bills {within} could be compared.") };
        let why = "Money needs at least 4 earlier bills from the same payee, or 8 in the same category, within the last year or two.";
        return state("Too little history to compare", format!("{could} {why} No possible duplicates were found."))
            .before_action("expenses/period-empty-choose", "Choose dates", |s: &mut App, _: &mut Tx| s.open_choose_dates())
            .build(k).key(key);
    }
    let words = if review.compared == 1 {
        format!("1 bill {within} was compared with earlier ones. It isn\u{2019}t much larger, and doesn\u{2019}t look like a duplicate.")
    } else {
        format!("{} bills {within} were compared with earlier ones. None is much larger, and none looks like a duplicate.", review.compared)
    };
    state("Nothing unusual", words).build(k).key(key)
}
