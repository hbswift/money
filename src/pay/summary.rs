//! A payday on the left, and the annual amounts it comes from on the right.

use rune::{Cursor, El, Tx, col, el, icon, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::pay::{Breakdown, Person};
use crate::model::Money;
use crate::ui::{MoneyText, card, headline, headline_label, icons, percent, series_color, theme};

pub(super) fn payday(s: &App, k: &Kit, p: &Person, b: &Breakdown, layout: crate::ui::Layout) -> El {
    let width = layout.width;
    let sym = s.symbol();
    let compact = width < 797.0;
    let left_w = if layout.wide() { width * 0.32 } else if compact { width } else { (width * 0.332).clamp(250.0, 402.0) };
    let pay = p.per_period(b.take_home);
    let amount = headline_label(k, Some(pay), &pay.format(sym), &pay.format_compact(sym), left_w - 2.0, layout.size(42.0, 64.0))
        .key("pay/paycheck").label(format!("Each payday: {}", pay.format(sym)));
    let title = format!("{}’s take-home pay", p.name);
    let n = p.frequency.per_year();
    let pid = p.id;
    let can_schedule = pay.is_positive() && !crate::ui::edits::locked();
    let mut accent = k.clone();
    accent.c.text_base = if can_schedule { k.c.text_accent } else { k.c.text_muted };
    let mut schedule_btn = rune_kit::Button::new("Schedule in Cash flow\u{2026}")
        .variant(rune_kit::ButtonVariant::Ghost)
        .control_size(rune_kit::ControlSize::Small)
        .disabled(!can_schedule)
        .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| s.open_schedule_from_pay(pid, tx)))
        .build(&accent)
        .key(format!("pay/schedule-income/{pid}"))
        .ml(-9.0);
    if !pay.is_positive() {
        schedule_btn = schedule_btn.append_control_description("No positive take-home amount is available. Enter an amount yourself.");
    }
    let left = col().w(left_w).min_w(0.0).gap(5.0).pt(2.0)
        .child(text(title.clone()).font(theme::body(14.0, 520.0, 19.0)).color(k.c.text_muted).role("heading")
            .single_line().truncate().help_when_truncated(title))
        .child(if pay.is_negative() { amount.color(theme::loss(k)) } else { amount })
        .child(text(format!("{} · {n} paydays", p.frequency.label())).font(k.ty.ui).color(k.c.text_muted)
            .label(format!("{} paid {}, {n} paydays a year", p.name, p.frequency.words())))
        .child(row().pt(3.0).child(schedule_btn));
    let salary = b.gross.format_whole(sym);
    let mut salary = text(salary).font(theme::body(14.0, 455.0, 18.0)).color(k.c.text_muted)
        .key("pay/salary").label(format!("Salary: {}", b.gross.format(sym))).shrink().min_w(0.0).truncate().single_line();
    if let Some(rate) = p.salary_on(s.today) {
        salary = salary.help(format!("{} a year since {}", rate.annual.format(sym), rate.from.short()));
    }
    let head = row().w_full().items_center().gap(7.0)
        .child(text("Annual salary").font(k.ty.ui_medium).color(k.c.text_base))
        .child(salary).child(el().grow(1.0))
        .child(crate::ui::buttons::link(k, "pay/change-salary", "Change salary".into(), |s: &mut App, _| s.open_change_salary()));
    let right = col().min_w(0.0).gap(10.0).child(head).child(shares(k, sym, b, layout));
    let main = if compact {
        col().gap(16.0).child(left).child(right.w_full())
    } else {
        row().gap(26.0).items_start().child(left).child(right.w(0.0).grow(1.0))
    };
    main.key("pay/person").w_full().pb(22.0).border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
}

fn shares(k: &Kit, sym: &str, b: &Breakdown, layout: crate::ui::Layout) -> El {
    let parts = [
        ("pay/take-home", "Take-home pay", b.take_home, series_color(k, 0)),
        ("pay/taxes", "Taxes", b.taxes, series_color(k, 2)),
        ("pay/deductions", "Deductions", b.before_tax + b.after_tax, series_color(k, 1)),
    ];
    let mut labels = row().w_full().items_start().gap(8.0).flex_wrap();
    let mut bar = row().w_full().h(layout.size(13.0, 26.0)).gap(3.0).clip_rounded(6.5).a11y_hidden();
    let mut body = col().w_full().gap(10.0);
    for (i, (key, title, amount, ink)) in parts.into_iter().enumerate() {
        let ratio = if b.gross.is_positive() { amount.to_units_f64() / b.gross.to_units_f64() } else { 0.0 };
        if amount.is_positive() {
            bar = bar.child(el().grow((ratio * 100.0) as f32).w(0.0).h_full().radius(3.5).fill(ink));
        }
        let share = if b.gross.is_positive() { format!("{title} · {}", percent(ratio)) } else { title.to_owned() };
        let label = if i == 0 { "Take-home a year" } else { title };
        let amount_line = MoneyText::new(amount, sym).whole().compact_if_huge().align_start()
            .style(theme::body(layout.size(15.0, 24.0), 595.0, layout.size(20.0, 31.0))).build(k).help(amount.format(sym));
        let leg = row().key(key).gap(6.0).items_start().label(format!("{label}: {}", amount.format(sym)))
            .child(el().size(8.0, 8.0).radius(4.0).mt(5.0).fill(ink))
            .child(col().gap(3.0)
                .child(text(share).font(theme::body(12.5, 455.0, 18.0)).color(k.c.text_muted).single_line())
                .child(amount_line));
        if i > 0 { labels = labels.child(el().grow(1.0)); }
        labels = labels.child(leg);
    }
    // A part-to-whole bar would be misleading for negative net pay.
    if b.take_home.is_negative() {
        body = body.child(text("Taxes and deductions exceed gross pay.").font(k.ty.small_medium).color(k.c.warning.fg).wrap());
    } else if b.gross.is_positive() {
        body = body.child(bar);
    }
    body.child(labels)
}

/// The total includes bonuses. Each person's row shows only their net
/// salary, so the components below always add up to the household figure.
pub(super) fn household(s: &App, k: &Kit, width: f32) -> El {
    let sym = s.symbol();
    let h = s.data.household(s.today);
    let total = h.total();
    let m = total.cents();
    let month = Money::from_cents(m / 12 + (m % 12 + m.signum() * 6) / 12);
    let expanded = s.pay.household_details;
    let head = row().key("pay/household-toggle").role("button").focusable(true).press_on_return()
        .label("Household take-home").expanded(expanded).gap(4.0).items_center().cursor(Cursor::Pointer)
        .on_press(|s: &mut App, _: &mut Tx| s.pay.household_details = !s.pay.household_details)
        .child(text("Household take-home").font(theme::SECTION_TITLE).color(k.c.text_base))
        .child(icon(if expanded { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 14.0).color(k.c.icon_muted));
    let value = headline(k, total, sym, width - 40.0, 28.0)
        .key("pay/household-take-home").label(format!("Household take-home: {}", total.format(sym)));
    let top = col().w_full().gap(3.0).child(row().child(k.focus_ring(head, 2.0, 2.0))).pt(1.0)
        .child(if total.is_negative_whole() { value.mt(8.0).color(theme::loss(k)) } else { value.mt(8.0) })
        .child(text(format!("{} a month on average", month.format_whole(sym))).font(k.ty.ui).color(k.c.text_muted)
            .key("pay/household-month").label(format!("A month: {}", month.format(sym))).wrap());
    let mut list = col().w_full().pt(11.0).gap(6.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak);
    let entry = |name: &str, m: Money, ink| row().w_full().min_h(18.0).gap(7.0).items_center()
        .child(el().size(7.0, 7.0).radius(4.0).fill(ink))
        .child(text(name.to_owned()).font(k.ty.ui).color(k.c.text_base).single_line()
            .truncate().min_w(0.0).w(0.0).grow(1.0).help_when_truncated(name.to_owned()))
        .child(MoneyText::new(m, sym).compact_if_huge().whole().style(k.ty.ui_medium).build(k).help(m.format(sym)));
    for (i, p) in s.data.pay.people.iter().enumerate() {
        let net = s.data.pay_outlook(p, s.today, 0).first().map_or(Money::ZERO, |y| y.take_home);
        let ink = if i == 1 { theme::teal(k) } else { series_color(k, i) };
        let person = entry(&p.name, net, ink).key(format!("pay/household-{}", p.id)).role("button").focusable(true)
            .press_on_return().cursor(Cursor::Pointer).radius(5.0).hover_fill(k.c.hover)
            .label(format!("Show {}’s pay, {} a year", p.name, net.format(sym)))
            .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| s.show_person_at(i)));
        list = list.child(k.focus_ring(person, 2.0, 2.0));
    }
    if !h.bonus_net.is_zero() {
        list = list.child(entry("Bonuses after withholding", h.bonus_net, series_color(k, 2)));
    }
    if expanded {
        list = list.child(el().h(1.0).w_full().my(5.0).fill(k.c.border_weak))
            .child(entry("Household salaries", h.salary, k.c.icon_muted)
                .key("pay/household-salary").label(format!("Household salaries: {}", h.salary.format(sym))))
            .child(entry("Taxes and deductions", h.salary - h.take_home, series_color(k, 1)))
            .child(entry("Net salaries", h.take_home, theme::teal(k)));
    }
    card(k).key("pay/household").w_full().padding(18.0).gap(14.0).child(top).child(list)
}
