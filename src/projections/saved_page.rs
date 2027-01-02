//! What a saved forecast assumed, to read: when it was saved, where it starts and ends, and each
//! account's balance, rate and monthly amount.

use rune::{Align, El, Tx, col, el, row, text};
use rune_kit::Kit;

use super::years_word;
use crate::app::App;
use crate::instant::switching;
use crate::model::projection::format_rate_percent;
use crate::model::projection_saved::{ForecastAccount, SavedForecast};
use crate::ui::theme::{self, tabular};
use crate::ui::{Layout, MoneyText, Screen, TopBar, badges, buttons, page};

fn account_row(s: &App, k: &Kit, i: usize, a: &ForecastAccount, width: f32, last: bool) -> El {
    let sym = s.money_fmt();
    let debt = a.is_liability();
    let start = match a.start {
        Some(m) => { let m = MoneyText::new(m, sym).compact_if_huge(); if debt { m.owed() } else { m }.column(k, width) }
        None => text("Not recorded").font(k.ty.ui).color(k.c.text_muted).align(Align::End).w(width),
    };
    let rate = text(format_rate_percent(a.annual_rate_bp)).key(format!("projections/rate-saved-{i}")).font(tabular(k.ty.ui)).color(k.c.text_base).align(Align::End).w(84.0).single_line();
    let monthly = if a.monthly.is_zero() && !sym.is_hidden() {
        text("\u{2014}").label("Nothing monthly").font(k.ty.ui).color(k.c.text_muted).align(Align::End).w(width)
    } else {
        MoneyText::new(a.monthly, sym).compact_if_huge().column(k, width)
    };
    let line = row().key(format!("projections/saved/assumed-{i}")).w_full().min_h(48.0).gap(12.0).items_center()
        .child(badges::account(k, a.category, &a.name).glyph(16.0))
        .child(col().grow(1.0).w(0.0).min_w(0.0)
            .child(text(a.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(a.name.clone()))
            .child(text(a.category.label()).font(k.ty.small).color(k.c.text_muted).single_line()))
        .child(start).child(rate).child(monthly);
    theme::row_rule(k, line, last)
}

fn table(s: &App, k: &Kit, f: &SavedForecast, debts: bool, width: f32) -> Option<El> {
    let rows: Vec<(usize, &ForecastAccount)> = f.accounts.iter().enumerate().filter(|(_, a)| a.is_liability() == debts).collect();
    let n = rows.len();
    if n == 0 {
        return None;
    }
    let (title, rate, monthly) = if debts { ("Liabilities", "Interest / yr", "Payment / mo") } else { ("Assets", "Growth / yr", "Monthly in") };
    let amount = if width >= 700.0 { 140.0 } else { 108.0 };
    let heading = |words: &str| text(words.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).single_line();
    let head = row().w_full().h(32.0).gap(12.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(heading(title).grow(1.0).w(0.0))
        .child(heading("Starting balance").w(amount).align(Align::End)).child(heading(rate).w(84.0).align(Align::End)).child(heading(monthly).w(amount).align(Align::End));
    Some(col().w_full().role("table").label(title).child(head)
        .children(rows.into_iter().enumerate().map(|(at, (i, a))| account_row(s, k, i, a, amount, at + 1 == n))))
}

pub fn view(s: &App, k: &Kit, f: &SavedForecast, layout: Layout) -> Screen {
    let back = buttons::back(k, "Saved forecasts", switching(|s: &mut App, _: &mut Tx| s.close_forecast_assumptions())).key("projections/saved/back");
    let fact = |label: &str, value: String| row().w_full().gap(16.0).items_start()
        .child(text(label.to_owned()).font(k.ty.ui).color(k.c.text_muted).w(132.0).single_line())
        .child(text(value).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0));
    let facts = col().key("projections/saved/facts").w_full().gap(8.0)
        .child(text(s.data.forecast_title(f)).font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").wrap())
        .child(fact("Scenario", f.scenario.clone()))
        .child(fact("Saved on", f.saved.short()))
        .child(fact("Starts from", format!("Your balances on {}", f.from.short())))
        .child(fact("Runs to", format!("{}, {}", f.ends().short(), years_word(f.horizon()))))
        .child(fact("Inflation", crate::model::inflation::rate_words(f.inflation_bp)).key("projections/inflation-saved"));
    let note = text("This is what the forecast was saved with. Changing a scenario, an account or a balance now doesn\u{2019}t change it, and it has no life events.")
        .font(k.ty.small).color(k.c.text_muted).wrap();
    let body = col().w_full().gap(24.0).child(facts)
        .children([false, true].into_iter().filter_map(|debts| table(s, k, f, debts, layout.width))).child(note).child(el());
    TopBar::new("Saved assumptions").back(back).fixed_row(super::view_row(s, k, layout.width, |_| None)).over(page(k, layout, "projections-saved-assumptions", [body]))
}
