//! Preview the effect of a salary without editing the person's salary history.

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, TextInput};

use crate::app::App;
use crate::model::Money;
use crate::model::pay::{Breakdown, Person};
use crate::ui::{MoneyText, headline_label, icons, symbol_before, theme};

pub(super) fn build(s: &App, k: &Kit, p: &Person, now: &Breakdown, width: f32) -> El {
    let sym = s.money_fmt();
    let draft = &s.pay.what_if;
    let empty = draft.edit.text.trim().is_empty();
    let parsed = draft.parse(s.currency_symbol(), false);
    let look = theme::inset_controls(k);
    let hidden = s.hide_amounts;
    let mut view_edit = None;
    let edit = crate::ui::masked_edit(&draft.edit, hidden, true, &mut view_edit);
    let on_changed = move |s: &mut App, _: &mut Tx| {
        let hidden = s.hide_amounts;
        let d = &mut s.pay.what_if;
        crate::ui::draw_masked(&mut d.edit, &mut d.prior, hidden, true);
    };
    let mut input = TextInput::new(edit).width(None).height(40.0).label("What if my salary were")
        .description("Annual salary for comparison only").placeholder(if s.hide_amounts { "Amount" } else { "120,000" }).text_style(theme::SECTION_TITLE)
        .trailing(text("per year").font(k.ty.small).color(k.c.text_muted).pr(4.0))
        .invalid(!empty && parsed.is_err()).caret_color(theme::blue(k));
    if !hidden {
        input = input.leading(symbol_before(k, sym, &draft.edit.text, theme::SECTION_TITLE).pl(4.0));
    }
    let field = crate::ui::apply_numeric_mask(
        input,
        &draft.edit.text,
        hidden,
        true,
        move |s: &mut App| crate::ui::sync_mask(&mut s.pay.what_if.edit, hidden, true),
        on_changed,
    )
    .on_edit(move |s: &mut App| crate::ui::sync_mask(&mut s.pay.what_if.edit, hidden, true))
    .on_change(on_changed)
    .build(&look).key("pay/what-if");
    let head = text("Try another salary").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading");
    let result = if empty {
        let hint = if now.income_tax.is_worked() {
            "Compare take-home pay without changing your salary. Tax brackets apply. Fixed deductions stay the same."
        } else {
            "Compare take-home pay without changing your salary. Percentages scale with pay. Fixed amounts stay the same."
        };
        text(hint).font(k.ty.ui).color(k.c.text_muted).wrap()
    } else {
        match parsed {
            Ok(salary) => comparison(s, k, p, now, &s.data.pay_breakdown(p, salary, s.today.year(), s.today), width - 2.0 * theme::INSET_PAD),
            Err(e) => text(e.to_string()).font(k.ty.ui).color(k.c.danger.fg).wrap().role("alert"),
        }
    };
    theme::inset_panel(k).key("pay/what-if-block").gap(12.0)
        .child(head).child(field).child(result.key("pay/what-if-result"))
}

fn comparison(s: &App, k: &Kit, p: &Person, now: &Breakdown, b: &Breakdown, width: f32) -> El {
    let sym = s.money_fmt();
    let net = p.per_period(b.take_home);
    let delta = net - p.per_period(now.take_home);
    let more = b.take_home - now.take_home;
    let words = if sym.is_hidden() {
        crate::model::MASK.to_owned()
    } else if more.is_zero() {
        "the same as now".to_owned()
    } else if more.is_positive() {
        format!("{} more than now", more.format_whole(sym))
    } else {
        format!("{} less than now", more.abs().format_whole(sym))
    };
    let ink = if sym.is_hidden() { k.c.text_base } else if delta.is_positive() { theme::gain(k) } else if delta.is_negative() { theme::loss(k) } else { k.c.text_base };
    let compact = if sym.is_hidden() { crate::model::MASK.to_owned() } else { format!("{}{}", if delta.is_positive() { "+" } else { "" }, delta.format_compact(sym)) };
    let change = headline_label(k, (!sym.is_hidden()).then_some(delta), &delta.format_signed(sym), &compact, width - 90.0, 24.0)
        .key("pay/what-if-delta").color(ink);
    let lead = row().w_full().gap(8.0).items_center().flex_wrap()
        .child(change).child(text("each payday").font(k.ty.ui).color(k.c.text_muted).pt(4.0));
    let line = |label: &str, amount: MoneyText, actual: Money, disclosure: Option<bool>| row().w_full().gap(8.0).items_center()
        .child(row().items_center().gap(4.0).grow(1.0).shrink().min_w(0.0)
            .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_base).shrink().min_w(0.0).wrap())
            .children(disclosure.map(|open| icon(if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 12.0).color(k.c.icon_muted))))
        .child(amount.compact_if_huge().style(k.ty.ui_medium).build(k).help(actual.format(sym)));
    let name = if sym.is_hidden() { "Annual change" } else if more.is_negative() { "Annual decrease" } else if more.is_positive() { "Annual increase" } else { "Annual change" };
    let mut details = col().w_full().gap(4.0)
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
        annual = col().key("pay/what-if-tax").w_full().gap(4.0).label(info.clone())
            .child(k.focus_ring(toggle, 2.0, 1.0))
            .children(open.then(|| text(info).key("pay/tax-comparison").font(k.ty.small).wrap().color(k.c.text_muted)));
    }
    details = details.child(annual).child(line(name, MoneyText::new(more, sym).change().whole(), more, None));
    col().w_full().gap(12.0).role("status")
        .label(format!("What if: take-home {} a year, {words}", b.take_home.format(sym)))
        .child(lead).child(el().w_full().h(1.0).fill(k.c.border_base)).child(details)
}
