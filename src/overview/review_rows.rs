//! The monthly review's checklist: what each row is called, what it found and its one button.

use rune::{El, Tx, col, el, row, text};
use rune_kit::Kit;

use super::review::{day, go, mark};
use super::review_actions::{Opens, Row};
use crate::app::App;
use crate::instant::switching;
use crate::model::book::plural;
use crate::model::loans::Unsure;
use crate::model::monthly_review::{Balances, Item, MonthReview, Standing};
use crate::model::{AccountId, Date, Money, MoneyFmt};
use crate::ui::theme;
use crate::ui::{buttons, icons};

pub(super) fn checklist(s: &App, k: &Kit, r: &MonthReview, month: Date) -> El {
    let (settled, all) = r.settled();
    let count = match (settled, all) {
        (_, 0) => None,
        (a, b) if a == b => Some("Nothing left open".to_owned()),
        (a, b) => Some(format!("{a} of {b} done")),
    };
    let head = row().w_full().min_h(24.0).gap(8.0).items_center()
        .child(text(format!("Review {}", month.month_long())).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0).w(0.0))
        .children(count.map(|c| text(c).font(k.ty.ui).color(k.c.text_muted).single_line()));
    // (How many are done isn't an amount: it shows while amounts are hidden.)
    let bar = (all > 0).then(|| {
        let done = settled as f32 / all as f32;
        row().key("progress").w_full().h(8.0).radius(4.0).clip_rounded(4.0).fill(theme::group(k)).a11y_hidden()
            .child(el().w_frac(done).h_full().radius(4.0).fill(k.c.bg_accent))
    });
    let n = r.items.len();
    let rows = r.items.iter().enumerate().map(|(i, item)| theme::row_rule(k, line(s, k, r, item), i + 1 == n));
    let list = if n == 0 {
        col().child(text("Nothing to check yet. Bills, income and balances for this month will show here.").font(k.ty.ui).color(k.c.text_muted).wrap())
    } else {
        col().w_full().children(rows)
    };
    col().key("overview/review/checklist").w_full().gap(8.0).child(head).children(bar).child(list.key("rows"))
}

fn line(s: &App, k: &Kit, r: &MonthReview, item: &Item) -> El {
    let standing = item.standing();
    let (title, glyph, found) = words(s, r, item);
    let (opens, label) = Opens::from(s, r, item);
    let at = Row::of(item);
    let button = if standing == Standing::Open || opens.is_form() {
        let action = if opens.changes_book() { buttons::row_edit(label) } else { buttons::section_action(label) };
        action.on_press(switching(move |s: &mut App, tx: &mut Tx| s.open_from_review(at, opens, tx))).build(k).key(at.key())
    } else {
        go(k, at, label, opens)
    };
    let state = match standing { Standing::Open => "To do. ", Standing::Settled => "Done. ", Standing::Look => "" };
    row().key(format!("{}-row", at.key())).w_full().min_h(56.0).py(8.0).gap(12.0).items_center()
        .child(mark(k, standing, glyph))
        .child(col().grow(1.0).w(0.0).min_w(0.0).label(format!("{title}. {state}{found}"))
            .child(text(title).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
            .child(text(found).font(k.ty.small).color(k.c.text_muted).wrap_anywhere()))
        .child(button)
}

/// `Alex`, `Alex and Sam`, `Alex, Sam and 2 more`.
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
    }
}

/// `$49.69 less than September`.
fn against(diff: Money, than: &str, sym: MoneyFmt<'_>) -> String {
    match diff {
        d if d.is_zero() => format!("The same as {than}"),
        d => format!("{} {} than {than}", d.abs().format(sym), if d.is_positive() { "more" } else { "less" }),
    }
}

fn words(s: &App, r: &MonthReview, item: &Item) -> (&'static str, &'static rune::Icon, String) {
    let d = &s.data;
    let year = r.period.from.year();
    let month = r.period.from.month_long();
    let debts = |ids: &mut dyn Iterator<Item = AccountId>| listed(&ids.map(|id| d.debt_label(id)).collect::<Vec<_>>());
    match item {
        Item::Import { rows, to_review } => {
            let left = plural(*rows, "transaction");
            let found = if *to_review == 0 { format!("{left} from {month} ready to add") } else { format!("{left} from {month} not added yet, {to_review} to review") };
            ("CSV import", &icons::IMPORT, found)
        }
        Item::Bills { logged, open, answered, skipped } => {
            let found = match (open.as_slice(), answered + skipped) {
                ([(id, _)], _) => format!("{} is usually logged by now", d.reminder(*id).map_or("A bill", |x| x.payee.as_str())),
                ([], 0) if *logged == 0 => format!("No bills logged in {month}"),
                ([], 0) => format!("{} logged", plural(*logged, "bill")),
                ([], _) => match (*answered, *skipped) {
                    (0, n) => format!("{} skipped", plural(n, "reminder")),
                    (1, 0) => "1 reminder answered".to_owned(),
                    (n, 0) if r.over => format!("All {n} reminders answered"),
                    (n, 0) => format!("{n} reminders answered"),
                    (n, m) => format!("{} answered, {m} skipped", plural(n, "reminder")),
                },
                (many, _) => {
                    let names: Vec<String> = many.iter().filter_map(|(id, _)| d.reminder(*id)).map(|x| x.payee.clone()).collect();
                    format!("{} are usually logged by now", listed(&names))
                }
            };
            ("Bills and reminders", &icons::EXPENSES, found)
        }
        Item::Loans { gaps, paid, notes, unlinked } => {
            let mut found = Vec::new();
            if !gaps.is_empty() { found.push(format!("No bill is linked to {}", debts(&mut gaps.iter().copied()))); }
            if *paid > 0 { found.push(format!("Payments logged for {}", plural(*paid, "loan"))); }
            for (why, says) in [(Unsure::Skipped, "skipped"), (Unsure::Elsewhere, "paid in another month"), (Unsure::Paused, "paused"), (Unsure::NotYet, "not logged yet")] {
                if notes.iter().any(|n| n.why == why) { found.push(format!("{} {says}", debts(&mut notes.iter().filter(|n| n.why == why).map(|n| n.debt)))); }
            }
            if !unlinked.is_empty() { found.push(format!("No bills are linked to {} yet", debts(&mut unlinked.iter().copied()))); }
            ("Loan payments", &icons::BOOK_HOUSE, found.join(". "))
        }
        Item::Income { sources, held, unrecorded, .. } => {
            let recorded = match sources.as_slice() {
                [] => format!("No income recorded in {month}"),
                [(a, n)] => format!("{n} from {a}"),
                [(a, n), (b, m)] => format!("{n} from {a} and {m} from {b}"),
                [(a, n), (b, m), rest @ ..] => format!("{n} from {a}, {m} from {b} and {} more", rest.iter().map(|(_, n)| n).sum::<usize>()),
            };
            let found = match (held.len(), *unrecorded) {
                (0, 0) => recorded,
                (0, n) => format!("{} not recorded", plural(n, "scheduled payment")),
                (n, _) => format!("{} may already be recorded", plural(n, "scheduled payment")),
            };
            ("Income", &icons::COINS, found)
        }
        Item::Balances(b) => {
            let found = match b {
                Balances::Recorded { on, accounts, carried, missing, .. } => {
                    let mut f = format!("{} recorded on {}", plural(*accounts, "account"), day(*on, year));
                    if *carried > 0 { f.push_str(&format!(", {carried} kept from before")); }
                    if *missing > 0 { f.push_str(&format!(", {missing} missing")); }
                    f
                }
                Balances::Missing { last } => {
                    match last { Some(l) => format!("None near {}. The last are from {}", day(r.period.to, year), day(*l, year)), None => "No balances recorded yet".into() }
                }
                Balances::BeforeFirst { first } => format!("Your first balances are from {}", first.short()),
                Balances::SoFar { last } => last.map_or_else(|| "No balances recorded yet".into(), |l| format!("Last recorded on {}", day(l, year))),
            };
            ("Balances", &icons::NET_WORTH, found)
        }
        Item::Spending { before, year_ago } => {
            let sym = s.money_fmt();
            let last = before.map(|diff| (diff, r.period.from.add_months(-1).month_long().to_owned()));
            let ago = year_ago.map(|(p, diff)| (diff, if r.over { format!("{} {}", p.from.month_long(), p.from.year()) } else { crate::model::periods::range_words(p) }));
            let all: Vec<(Money, String)> = last.into_iter().chain(ago).collect();
            let found = if sym.is_hidden() {
                format!("Compared with {}", listed(&all.into_iter().map(|(_, than)| than).collect::<Vec<_>>()))
            } else {
                all.iter().map(|(diff, than)| against(*diff, than, sym)).collect::<Vec<_>>().join(", ")
            };
            ("Spending changes", &icons::UP_DOWN, found)
        }
        Item::Goals { first, stands, count } => {
            let name = d.goal(*first).map_or("", |g| g.name.as_str());
            let more = if *count > 1 { format!(", and {} more", count - 1) } else { String::new() };
            let found = match stands {
                // (The one that is named is the nearest to its target.)
                _ if s.hide_amounts => plural(*count, "goal"),
                Some(g) if g.reached => format!("{name} has reached its target as of {}{more}", day(g.as_of, year)),
                Some(g) => format!("{name} is {} funded as of {}{more}", crate::projections::goals::percent_words(g.tenths, s.money_fmt()), day(g.as_of, year)),
                None => format!("{name} needs a balance for every account{more}"),
            };
            ("Goals", &icons::BOOK_STAR, found)
        }
    }
}
