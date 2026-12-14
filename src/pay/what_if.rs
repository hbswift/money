//! Preview the effect of a salary without editing the person's salary history.

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use crate::app::App;
use crate::model::Money;
use crate::model::pay::{Breakdown, Person};
use crate::ui::{MoneyText, headline_label, icons, theme};

pub(super) fn build(s: &App, k: &Kit, p: &Person, now: &Breakdown, width: f32) -> El {
    let sym = s.symbol();
    let draft = &s.pay.what_if;
    let empty = draft.edit.text.trim().is_empty();
    let parsed = draft.parse(sym, false);
    let mut look = k.clone();
    look.c.bg_base = theme::pair(k, "#ffffff", "#292d34");
    let field = TextInput::new(&draft.edit).width(None).height(41.0).label("What if my salary were")
        .description("Annual salary for comparison only").placeholder("120,000").text_style(theme::body(17.0, 560.0, 21.0))
        .leading(text(sym.to_owned()).font(theme::body(17.0, 500.0, 21.0)).color(k.c.text_muted).pl(4.0))
        .trailing(text("per year").font(k.ty.small).color(k.c.text_muted).pr(3.0))
        .invalid(!empty && parsed.is_err()).caret_color(theme::blue(k))
        .on_edit(|s: &mut App| &mut s.pay.what_if.edit)
        .on_change(|s: &mut App, _: &mut Tx| {
            let d = &mut s.pay.what_if;
            crate::ui::grouping::after_edit(&mut d.edit, &mut d.seen);
        })
        .build(&look).key("pay/what-if")
        .on_key_preview(crate::ui::grouping::comma_keys(|s: &mut App| &mut s.pay.what_if.edit));
    let head = row().w_full().items_center()
        .child(text("Try another salary").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
        .child(icon(&icons::PROJECTIONS, 18.0).color(k.c.text_accent));
    let result = if empty {
        let hint = if now.income_tax.is_worked() {
            "Enter an annual salary to compare take-home pay. Income tax follows the brackets. Fixed deductions stay the same."
        } else {
            "Enter an annual salary to compare take-home pay. Percentage lines scale with salary. Fixed amounts stay the same."
        };
        text(hint).font(k.ty.ui).color(k.c.text_muted).wrap()
    } else {
        match parsed {
            Ok(salary) => comparison(s, k, p, now, &p.breakdown(salary, s.today.year()), width - 38.0),
            Err(e) => text(e.to_string()).font(k.ty.ui).color(k.c.danger.fg).wrap().role("alert"),
        }
    };
    col().key("pay/what-if-block").w_full().padding(19.0).radius(16.0).gap(14.0)
        .fill(theme::tint(k)).child(head).child(field).child(result.key("pay/what-if-result"))
}

fn comparison(s: &App, k: &Kit, p: &Person, now: &Breakdown, b: &Breakdown, width: f32) -> El {
    let sym = s.symbol();
    let net = p.per_period(b.take_home);
    let delta = net - p.per_period(now.take_home);
    let more = b.take_home - now.take_home;
    let words = if more.is_zero() {
        "the same as now".to_owned()
    } else if more.is_positive() {
        format!("{} more than now", more.format_whole(sym))
    } else {
        format!("{} less than now", more.abs().format_whole(sym))
    };
    let ink = if delta.is_positive() { theme::gain(k) } else if delta.is_negative() { theme::loss(k) } else { k.c.text_base };
    let compact = format!("{}{}", if delta.is_positive() { "+" } else { "" }, delta.format_compact(sym));
    let change = headline_label(k, Some(delta), &delta.format_signed(sym), &compact, width - 90.0, 24.0)
        .key("pay/what-if-delta").color(ink);
    let lead = row().w_full().gap(7.0).items_center().flex_wrap()
        .child(change).child(text("each payday").font(k.ty.ui).color(k.c.text_muted).pt(5.0));
    let line = |label: &str, amount: MoneyText, actual: Money, disclosure: Option<bool>| row().w_full().gap(7.0).items_center()
        .child(row().items_center().gap(3.0).grow(1.0).shrink().min_w(0.0)
            .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_base).shrink().min_w(0.0).wrap())
            .children(disclosure.map(|open| icon(if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 12.0).color(k.c.icon_muted))))
        .child(amount.compact_if_huge().style(k.ty.ui_medium).build(k).help(actual.format(sym)));
    let name = if more.is_negative() { "Annual decrease" } else if more.is_positive() { "Annual increase" } else { "Annual change" };
    let mut details = col().w_full().gap(5.0)
        .child(line("New take-home pay", MoneyText::new(net, sym), net, None));
    let mut annual = line("Annual take-home", MoneyText::new(b.take_home, sym).whole(), b.take_home,
        b.income_tax.is_worked().then_some(s.pay.compare_taxes));
    let taxes: Vec<String> = b.income_tax.lines().map(|w| {
        let was = now.income_tax.lines().find(|x| x.level == w.level).map(|x| x.tax).unwrap_or_default();
        format!("{} {} a year (now {})", w.name, w.tax.format_whole(sym), was.format_whole(sym))
    }).collect();
    if !taxes.is_empty() {
        let info = format!("{}.", taxes.join("; "));
        let open = s.pay.compare_taxes;
        let toggle = annual.key("pay/compare-taxes").role("button").focusable(true).press_on_return()
            .label(format!("Annual take-home {}. {} income tax comparison", b.take_home.format(sym), if open { "Hide" } else { "Show" }))
            .help("Compare income tax").radius(4.0).hover_fill(k.c.hover).cursor(Cursor::Pointer)
            .expanded(open)
            .on_press(|s: &mut App, _: &mut Tx| s.pay.compare_taxes = !s.pay.compare_taxes);
        annual = col().key("pay/what-if-tax").w_full().gap(5.0).label(info.clone())
            .child(k.focus_ring(toggle, 2.0, 1.0))
            .children(open.then(|| text(info).key("pay/tax-comparison").font(k.ty.small).wrap().color(k.c.text_muted)));
    }
    details = details.child(annual).child(line(name, MoneyText::new(more, sym).change().whole(), more, None));
    col().w_full().gap(11.0).role("status")
        .label(format!("What if: take-home {} a year, {words}", b.take_home.format(sym)))
        .child(lead).child(el().w_full().h(1.0).fill(k.c.border_base)).child(details)
}
