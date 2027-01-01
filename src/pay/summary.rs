//! A payday on the left, and the annual amounts it comes from on the right.

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::pay::{Breakdown, Person};
use crate::model::Money;
use crate::ui::{MoneyText, card, headline, headline_label, icons, percent, series_color, theme};

pub(super) fn payday(s: &App, k: &Kit, p: &Person, b: &Breakdown, layout: crate::ui::Layout) -> El {
    let width = layout.width;
    let sym = s.money_fmt();
    let compact = width < 797.0;
    let left_w = if layout.wide() { width * 0.32 } else if compact { width } else { (width * 0.332).clamp(250.0, 402.0) };
    let pay = p.per_period(b.take_home);
    let amount = headline_label(k, Some(pay), &pay.format(sym), &pay.format_compact(sym), left_w - 2.0, layout.size(theme::HEADLINE.size, 64.0))
        .key("pay/paycheck").label(format!("Each payday: {}", pay.format(sym)));
    let title = format!("{}’s take-home pay", p.name);
    let n = p.frequency.per_year();
    let pid = p.id;
    let can_schedule = (pay.is_positive() || sym.is_hidden()) && !crate::ui::edits::locked();
    let mut accent = k.clone();
    accent.c.text_base = if can_schedule { k.c.text_accent } else { k.c.text_muted };
    let mut schedule_btn = rune_kit::Button::new("Schedule in Cash flow")
        .variant(rune_kit::ButtonVariant::Ghost)
        .control_size(rune_kit::ControlSize::Small)
        .disabled(!can_schedule)
        .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| s.open_schedule_from_pay(pid, tx)))
        .build(&accent)
        .key(format!("pay/schedule-income/{pid}"))
        .ml(-8.0);
    if !pay.is_positive() && !sym.is_hidden() {
        schedule_btn = schedule_btn.append_control_description("No positive take-home amount is available. Enter an amount yourself.");
    }
    let left = col().w(left_w).min_w(0.0).gap(4.0)
        .child(text(title.clone()).font(theme::CARD_LABEL).color(k.c.text_muted).role("heading")
            .single_line().truncate().help_when_truncated(title))
        .child(if !sym.is_hidden() && pay.is_negative() { amount.color(theme::loss(k)) } else { amount })
        .child(text(format!("{} · {n} paydays", p.frequency.label())).font(k.ty.ui).color(k.c.text_muted)
            .label(format!("{} paid {}, {n} paydays a year", p.name, p.frequency.words())))
        .child(row().pt(4.0).child(schedule_btn));
    let salary = b.gross.format_whole(sym);
    let mut salary = text(salary).font(theme::tabular(theme::CARD_LABEL)).color(k.c.text_base)
        .key("pay/salary").label(format!("Salary: {}", b.gross.format(sym))).shrink().min_w(0.0).truncate().single_line();
    if let Some(rate) = p.salary_on(s.today) {
        salary = salary.help(format!("{} a year since {}", rate.annual.format(sym), rate.from.short()));
    }
    let head = row().w_full().items_center().gap(8.0)
        .child(text("Annual salary").font(theme::CARD_LABEL).color(k.c.text_muted))
        .child(salary).child(el().grow(1.0))
        .child(crate::ui::buttons::link(k, "pay/change-salary", "Change salary".into(), |s: &mut App, _| s.open_change_salary()));
    let right = col().min_w(0.0).gap(8.0).child(head).child(shares(k, sym, b, layout));
    let main = if compact {
        col().gap(16.0).child(left).child(right.w_full())
    } else {
        row().gap(24.0).items_start().child(left).child(right.w(0.0).grow(1.0))
    };
    main.key("pay/person").w_full().pb(layout.gap()).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
}

fn shares(k: &Kit, sym: crate::model::MoneyFmt<'_>, b: &Breakdown, layout: crate::ui::Layout) -> El {
    let parts = [
        ("pay/take-home", "Take-home pay", b.take_home, series_color(k, 0)),
        ("pay/taxes", "Taxes", b.taxes, series_color(k, 2)),
        ("pay/deductions", "Deductions", b.before_tax + b.after_tax, series_color(k, 1)),
    ];
    let mut labels = row().w_full().items_start().gap(8.0).flex_wrap();
    let mut bar = row().w_full().h(layout.size(12.0, 24.0)).gap(4.0).clip_rounded(k.radius.sm).a11y_hidden();
    let mut body = col().w_full().gap(8.0);
    for (i, (key, title, amount, ink)) in parts.into_iter().enumerate() {
        let ratio = if b.gross.is_positive() { amount.to_units_f64() / b.gross.to_units_f64() } else { 0.0 };
        if amount.is_positive() {
            bar = bar.child(el().grow((ratio * 100.0) as f32).w(0.0).h_full().fill(ink));
        }
        let share = if sym.is_hidden() || b.gross.is_positive() { format!("{title} · {}", percent(ratio, sym)) } else { title.to_owned() };
        let label = if i == 0 { "Take-home a year" } else { title };
        let amount_line = MoneyText::new(amount, sym).whole().compact_if_huge().align_start()
            .style(theme::display(layout.size(16.0, 24.0))).build(k).help(amount.format(sym));
        let leg = row().key(key).gap(4.0).items_start().label(format!("{label}: {}", amount.format(sym)))
            .child(el().size(8.0, 8.0).radius(4.0).mt(4.0).fill(ink))
            .child(col().gap(4.0)
                .child(text(share).font(k.ty.small).color(k.c.text_muted).single_line())
                .child(amount_line));
        if i > 0 { labels = labels.child(el().grow(1.0)); }
        labels = labels.child(leg);
    }
    // A part-to-whole bar would be misleading for negative net pay.
    if sym.is_hidden() {
        body = body.child(crate::ui::privacy::neutral_bar(k, layout.size(12.0, 24.0)));
    } else if b.take_home.is_negative() {
        body = body.child(text("Taxes and deductions exceed gross pay.").font(k.ty.small_medium).color(k.c.warning.fg).wrap());
    } else if b.gross.is_positive() {
        body = body.child(bar);
    }
    body.child(labels)
}

/// The total includes bonuses. Each person's row shows only their net
/// salary, so the components below always add up to the household figure.
pub(super) fn household(s: &App, k: &Kit, width: f32) -> El {
    let sym = s.money_fmt();
    let h = s.data.household(s.today);
    let total = h.total();
    let m = total.cents();
    let month = Money::from_cents(m / 12 + (m % 12 + m.signum() * 6) / 12);
    let expanded = s.pay.household_details;
    let head = row().key("pay/household-toggle").role("button").focusable(true).press_on_return()
        .label("Household take-home").expanded(expanded).w_full().min_h(24.0).gap(4.0).items_center()
        .radius(k.radius.sm).hover_fill(k.c.hover).cursor(Cursor::Pointer)
        .on_press(|s: &mut App, _: &mut Tx| s.pay.household_details = !s.pay.household_details)
        .child(text("Household take-home").font(theme::SECTION_TITLE).color(k.c.text_base).grow(1.0))
        .child(icon(if expanded { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 12.0).color(k.c.icon_muted));
    let value = headline(k, total, sym, width - 2.0 * theme::INSET_PAD, 28.0)
        .key("pay/household-take-home").label(format!("Household take-home: {}", total.format(sym)));
    let top = col().w_full().gap(4.0).child(k.focus_ring(head, 2.0, 2.0))
        .child(if !sym.is_hidden() && total.is_negative_whole() { value.color(theme::loss(k)) } else { value })
        .child(text(format!("{} a month on average", month.format_whole(sym))).font(k.ty.ui).color(k.c.text_muted)
            .key("pay/household-month").label(format!("A month: {}", month.format(sym))).wrap());
    let mut list = col().w_full().pt(12.0).gap(4.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak);
    let entry = |name: &str, m: Money, person: bool| row().w_full().min_h(24.0).gap(8.0).items_center()
        .child(text(name.to_owned()).font(k.ty.ui).color(if person { k.c.text_accent } else { k.c.text_base }).single_line()
            .truncate().min_w(0.0).w(0.0).grow(1.0).help_when_truncated(name.to_owned()))
        .child(MoneyText::new(m, sym).compact_if_huge().whole().style(k.ty.ui_medium).build(k).help(m.format(sym)));
    for (i, p) in s.data.pay.people.iter().enumerate() {
        let net = s.data.pay_outlook(p, s.today, 0).first().map_or(Money::ZERO, |y| y.take_home);
        let person = entry(&p.name, net, true).key(format!("pay/household-{}", p.id)).role("button").focusable(true)
            .press_on_return().cursor(Cursor::Pointer).radius(k.radius.sm).hover_fill(k.c.hover)
            .label(format!("Show {}’s pay, {} a year", p.name, net.format(sym)))
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| s.show_person_at(i)));
        list = list.child(k.focus_ring(person, 2.0, 2.0));
    }
    if !h.bonus_net.is_zero() {
        list = list.child(entry("Bonuses after withholding", h.bonus_net, false));
    }
    if expanded {
        list = list.child(theme::divider(k).my(4.0))
            .child(entry("Household salaries", h.salary, false)
                .key("pay/household-salary").label(format!("Household salaries: {}", h.salary.format(sym))))
            .child(entry("Taxes and deductions", h.salary - h.take_home, false))
            .child(entry("Net salaries", h.take_home, false));
    }
    card(k).key("pay/household").padding(theme::INSET_PAD).gap(12.0).child(top).child(list)
}
