//! Cash flow's Next 12 months view (windows 99, 100, 109–113, 118, 122).
//!
//! Shows scheduled income month by month over the next 12 full calendar months against one
//! monthly spending figure (starting at the book's trailing 12-full-month average, with
//! live session-only trial edits) and one comparison line against Projections' Expected
//! scenario.

use rune::{El, Key, KeyEvent, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, TextInput};

use super::ahead_table::{forecast_table, projections_line};
use crate::app::App;
use crate::model::forecast::{AverageOutcome, Forecast, ForecastError, SpendingHistory};
use crate::model::{Money, ParseMoneyError};
use crate::ui::{AmountDraft, EmptyState, buttons, icons, info, theme};

const SPENDING_KEY: &str = "cashflow/ahead/spending";

impl App {
    /// Active effective spending amount for Next 12 months: the live edited draft if dirty,
    /// else the committed custom trial, else the trailing average; `None` while the dirty
    /// field is blank/invalid or no bills exist.
    pub fn ahead_effective_spending(&self, hist: &SpendingHistory) -> Option<Money> {
        if self.cashflow.ahead_draft_dirty
            && let Some(d) = &self.cashflow.ahead_draft
        {
            if d.error.is_some() {
                return None;
            }
            return match Money::parse(&d.edit.text, self.currency_symbol()) {
                Ok(m) if !m.is_negative() => Some(m),
                _ => None,
            };
        }
        self.cashflow.ahead_custom.or_else(|| hist.default_spending())
    }

    /// Re-parses the live Monthly spending draft after each edit (does not overwrite the last
    /// committed trial until Return or blur so Escape restores the committed value).
    pub fn on_ahead_spending_change(&mut self) {
        let sym = self.currency_symbol().to_owned();
        let hidden = self.hide_amounts;
        self.cashflow.ahead_draft_dirty = true;
        let Some(d) = self.cashflow.ahead_draft.as_mut() else { return };
        crate::ui::draw_masked(&mut d.edit, &mut d.prior, hidden, true);
        let raw = d.edit.text.trim();
        if raw.is_empty() {
            d.error = None;
            return;
        }
        match Money::parse(raw, &sym) {
            Ok(m) if m.is_negative() => {
                d.error = Some("Enter zero or a positive amount.".into());
            }
            Ok(_) => {
                d.error = None;
            }
            Err(ParseMoneyError::Negative) => {
                d.error = Some("Enter zero or a positive amount.".into());
            }
            Err(e) => {
                d.error = Some(e.to_string());
            }
        }
    }

    /// Formats a valid draft to two decimals on Return/blur, or shows inline blank error.
    /// A pristine focused field (no edits made) is dropped so it keeps tracking the average.
    pub fn commit_ahead_spending(&mut self) {
        if !self.cashflow.ahead_draft_dirty {
            self.cashflow.ahead_draft = None;
            return;
        }
        let sym = self.currency_symbol().to_owned();
        let Some(d) = self.cashflow.ahead_draft.as_mut() else { return };
        let raw = d.edit.text.trim();
        if raw.is_empty() {
            d.error = Some("Enter monthly spending.".into());
            return;
        }
        match Money::parse(raw, &sym) {
            Ok(m) if m.is_negative() => {
                d.error = Some("Enter zero or a positive amount.".into());
            }
            Ok(m) => {
                d.error = None;
                d.set_text(m.format_plain());
                self.cashflow.ahead_custom = Some(m);
                self.cashflow.ahead_draft_dirty = false;
            }
            Err(ParseMoneyError::Negative) => {
                d.error = Some("Enter zero or a positive amount.".into());
            }
            Err(e) => {
                d.error = Some(e.to_string());
            }
        }
    }

    /// Reverts the spending field on Escape to the last valid committed value or average.
    pub fn revert_ahead_spending(&mut self) {
        self.cashflow.ahead_draft_dirty = false;
        self.cashflow.ahead_draft = None;
    }

    /// Resets Monthly spending back to the book's trailing average.
    pub fn reset_ahead_spending(&mut self) {
        self.cashflow.ahead_draft = None;
        self.cashflow.ahead_draft_dirty = false;
        self.cashflow.ahead_custom = None;
    }
}

fn ensure_draft(s: &mut App) -> &mut AmountDraft {
    if s.cashflow.ahead_draft.is_none() {
        let hist = s.data.spending_history(s.today);
        let seed = s.cashflow.ahead_custom.or_else(|| hist.default_spending());
        s.cashflow.ahead_draft = Some(AmountDraft::grouped(seed));
    }
    s.cashflow.ahead_draft.as_mut().unwrap()
}

pub fn page(s: &App, k: &Kit, layer: &mut Vec<El>, layout: crate::ui::Layout, compact: bool) -> Vec<El> {
    let cached = s.cashflow.ahead_cache.get_or_compute((s.data_revision, s.today), || {
        (s.data.spending_history(s.today), s.data.forecast_next_12_months(s.today, None))
    });
    let hist = &cached.0;
    let spending = s.ahead_effective_spending(hist);
    let mut out = vec![spending_bar(s, k, layer, hist, spending, compact)];

    if hist.has_loan_gap {
        let gap_window = hist.window;
        let gap_month = hist.loan_gap_month;
        out.push(
            row()
                .key("cashflow/ahead/loan-gap")
                .w_full()
                .gap(8.0)
                .items_center()
                .role("status")
                .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
                .child(
                    text("Some loan payments may be missing. The average uses logged bills only.")
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .wrap()
                        .grow(1.0)
                        .w(0.0),
                )
                .child(
                    buttons::section_action("Review")
                        .on_press(crate::instant::switching(move |s: &mut App, _: &mut Tx| {
                            if let Some(w) = gap_window {
                                s.set_cashflow_period(crate::model::periods::Choice::Dates(w));
                            }
                            s.set_cashflow_view(super::View::Months);
                            s.cashflow.review = gap_month;
                        }))
                        .build(k)
                        .key("cashflow/ahead/loan-gap-review"),
                ),
        );
    }

    let forecast = match cached.1.as_ref().map_err(|&e| e).and_then(|base| base.with_spending(spending)) {
        Ok(f) => f,
        Err(ForecastError::OutOfSupportedRange) => {
            out.push(
                EmptyState::new("There aren\u{2019}t 12 full months left in the supported date range.", "")
                    .icon(&icons::CALENDAR).short().build(k).key("cashflow/ahead/out-of-range"),
            );
            return out;
        }
        Err(ForecastError::Overflow) => {
            out.push(
                EmptyState::new("This total is too large to show.", "Check your scheduled amounts or monthly spending.")
                    .icon(&icons::WARNING).short().build(k).key("cashflow/ahead/overflow"),
            );
            return out;
        }
    };

    if !forecast.has_schedules {
        let range_words = format!(
            "{} {} through {} {}",
            forecast.range.from.month_long(),
            forecast.range.from.year(),
            forecast.range.to.month_long(),
            forecast.range.to.year()
        );
        out.push(
            EmptyState::new(
                "No scheduled income",
                format!("Add a schedule to see what you\u{2019}d keep or be short each month from {range_words}."),
            )
            .icon(&icons::CALENDAR)
            .short()
            .action_icon(&icons::PLUS)
            .action("cashflow/ahead/empty-new", "New schedule", |s: &mut App, tx: &mut Tx| {
                s.open_new_schedule_from_ahead(tx);
            })
            .build(k)
            .key("cashflow/ahead/empty"),
        );
        return out;
    }

    if !forecast.has_horizon_activity {
        let range = format!("{} \u{2013} {}", forecast.range.from.month_year(), forecast.range.to.month_year());
        let detail = if let Some(next) = forecast.next_after_horizon {
            format!("The next payment is {}.", next.short())
        } else if let Some(last) = forecast.last_before_horizon {
            format!("The last scheduled payment is {}.", last.short())
        } else {
            "Your schedules have ended or have no payments in these 12 months.".to_owned()
        };
        let _looking = crate::ui::edits::looking();
        out.push(
            EmptyState::new(format!("No payments scheduled for {range}"), detail)
                .icon(&icons::CALENDAR)
                .short()
                .before_action(
                    "cashflow/ahead/no-horizon-schedules",
                    "View schedules",
                    crate::instant::switching(|s: &mut App, _: &mut Tx| s.set_cashflow_view(super::View::Schedules)),
                )
                .build(k)
                .key("cashflow/ahead/no-horizon"),
        );
        return out;
    }

    let stats = stat_strip(s, k, &forecast, layout, compact);
    let table = forecast_table(s, k, &forecast, layout, compact);
    let comparison = projections_line(s, k, &forecast);
    if layout.wide() {
        let detail = col().gap(layout.gap()).child(table).child(comparison);
        out.push(layout.columns(stats, super::months::totals_width(layout), detail));
    } else {
        out.extend([stats, table, comparison]);
    }
    out
}

/// Monthly spending input, Use average button, comparison/error text, and info popover.
fn spending_bar(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    hist: &SpendingHistory,
    spending: Option<Money>,
    compact: bool,
) -> El {
    // Looking-only: typing a spending trial stays usable even in a read-only newer book!
    let _looking = crate::ui::edits::looking();
    let sym = s.money_fmt();
    let expected_seed = s.cashflow.ahead_custom.or_else(|| hist.default_spending());
    let expected_plain = expected_seed.map(|m| m.format_plain()).unwrap_or_default();
    let fallback_draft;
    let draft = match &s.cashflow.ahead_draft {
        Some(d) if s.cashflow.ahead_draft_dirty || (d.edit.focused && d.edit.text == expected_plain) => d,
        _ => {
            fallback_draft = AmountDraft::grouped(expected_seed);
            &fallback_draft
        }
    };
    let input_w = if compact { 116.0 } else { 142.0 };
    let style = theme::tabular(k.ty.ui_medium);
    let hidden = s.hide_amounts;
    let shown = if draft.edit.text.is_empty() { "Amount".to_owned() } else { crate::ui::numeric_drawn(&draft.edit.text, hidden) };
    let measure = |t: &str| rune::text::measure(t, &[], style, None).0.ceil();
    let pad_x = k.metrics.field.unwrap_or_else(|| rune_kit::FieldMetrics::kit(k)).padding_x;
    let space = (input_w - 2.0 * pad_x - 9.0 - measure(&shown)).max(crate::ui::symbol_room(sym, &draft.edit.text, style));
    let prefix = crate::ui::symbol_before(k, sym, &draft.edit.text, style).w(space);
    let mut view_edit = None;
    let edit = crate::ui::masked_edit(&draft.edit, hidden, true, &mut view_edit);
    let input = crate::ui::apply_numeric_mask(
        TextInput::new(edit).label("Monthly spending").placeholder("Amount").width(Some(input_w)).height(32.0)
            .text_style(style).invalid(draft.error.is_some()).leading(prefix).select_all_on_focus(true),
        &draft.edit.text,
        hidden,
        true,
        move |s: &mut App| crate::ui::sync_mask(&mut ensure_draft(s).edit, hidden, true),
        |s: &mut App, _: &mut Tx| s.on_ahead_spending_change(),
    )
    .on_edit(move |s: &mut App| crate::ui::sync_mask(&mut ensure_draft(s).edit, hidden, true))
    .on_change(|s: &mut App, _: &mut Tx| s.on_ahead_spending_change())
    .on_blur(|s: &mut App, _: &mut Tx| s.commit_ahead_spending())
    .build(k)
    .key(SPENDING_KEY);

    let input_wrap = row()
        .on_key_preview(|s: &mut App, ev: &KeyEvent, _: &mut Tx| match ev.key {
            Key::Enter => {
                s.commit_ahead_spending();
                true
            }
            Key::Escape => {
                s.revert_ahead_spending();
                true
            }
            _ => false,
        })
        .child(input);

    let is_custom = s.cashflow.ahead_custom.is_some() || s.cashflow.ahead_draft_dirty;
    let show_reset = hist.default_spending().is_some() && is_custom;
    let reset_btn = show_reset.then(|| {
        Button::new("Use average")
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .icon(&icons::RESET_VALUE)
            .on_press(|s: &mut App, _: &mut Tx| s.reset_ahead_spending())
            .build(k)
            .key("cashflow/ahead/use-average")
    });

    let (status_text, is_error) = spending_status(sym, hist, draft, is_custom, spending);
    let status_el = text(status_text)
        .font(if compact { k.ty.small } else { k.ty.ui })
        .color(if is_error { k.c.danger.fg } else { k.c.text_muted })
        .wrap()
        .grow(1.0)
        .w(0.0)
        .min_w(140.0);
    let status_el = if is_error { status_el.role("alert") } else { status_el };

    let info_words = about_spending_words(hist);
    let info_btn = info::info_tip(
        k,
        layer,
        "cashflow/ahead/spending-info",
        "About monthly spending",
        &info_words,
        s.cashflow.ahead_info_open,
        |s: &mut App, open| s.cashflow.ahead_info_open = open,
    );

    row()
        .key("cashflow/ahead/spending-bar")
        .w_full()
        .gap(if compact { 8.0 } else { 12.0 })
        .items_center()
        .flex_wrap()
        .child(text("Monthly spending").font(k.ty.ui_medium).color(k.c.text_base).single_line())
        .child(input_wrap)
        .children(reset_btn)
        .child(status_el)
        .child(info_btn)
}

fn spending_status(
    sym: crate::model::MoneyFmt<'_>,
    hist: &SpendingHistory,
    draft: &AmountDraft,
    trial_active: bool,
    spending: Option<Money>,
) -> (String, bool) {
    if let Some(err) = &draft.error {
        return (err.clone(), true);
    }
    if hist.outcome == AverageOutcome::Overflow {
        return ("This total is too large to show.".into(), true);
    }
    if let AverageOutcome::NegativeRefunds(mag) = hist.outcome
        && spending.is_none()
    {
        return (
            if sym.is_hidden() { "Enter a spending amount.".into() } else { format!("Refunds exceeded bills by {} a month. Enter a spending amount.", mag.format(sym)) },
            false,
        );
    }
    if trial_active && let Some(s) = spending {
        return match hist.default_spending() {
            Some(avg) => {
                let suffix = if hist.observed_months < 12 {
                    format!(" ({} {} with bills)", hist.observed_months, if hist.observed_months == 1 { "month" } else { "months" })
                } else {
                    String::new()
                };
                if sym.is_hidden() { (format!("You averaged {} a month.{suffix}", avg.format(sym)), false) }
                else if avg > s { (format!("You averaged {} a month, {} over.{suffix}", avg.format(sym), (avg - s).format(sym)), false) }
                else if avg < s { (format!("You averaged {} a month, {} under.{suffix}", avg.format(sym), (s - avg).format(sym)), false) }
                else { (format!("Your average matches this amount.{suffix}"), false) }
            }
            None => match hist.outcome {
                AverageOutcome::NegativeRefunds(mag) if !sym.is_hidden() => {
                    (format!("Refunds exceeded bills by {} a month.", mag.format(sym)), false)
                }
                AverageOutcome::NegativeRefunds(_) => ("Average not available to compare with.".into(), false),
                _ => ("No past bills to compare with.".into(), false),
            },
        };
    }
    match hist.outcome {
        AverageOutcome::Available(_) => {
            if hist.observed_months == 12
                && let Some((a, b)) = hist.contiguous
            {
                (format!("Average of all bills \u{b7} {} \u{2013} {}", a.month_year(), b.month_year()), false)
            } else if hist.observed_months == 1
                && let Some((a, _)) = hist.contiguous
            {
                (format!("Based on 1 month with bills \u{b7} {}", a.month_year()), false)
            } else if let Some((a, b)) = hist.contiguous {
                let span = if a.year() == b.year() {
                    format!("{} \u{2013} {}", a.month_short(), b.month_year())
                } else {
                    format!("{} \u{2013} {}", a.month_year(), b.month_year())
                };
                (format!("Based on {} months with bills \u{b7} {span}", hist.observed_months), false)
            } else {
                (format!("Based on {} of the last 12 months with bills.", hist.observed_months), false)
            }
        }
        AverageOutcome::NoBills => ("No bills in the last 12 full months. Enter an amount to try.".into(), false),
        AverageOutcome::NegativeRefunds(_) | AverageOutcome::Overflow => (String::new(), false),
    }
}

fn about_spending_words(hist: &SpendingHistory) -> String {
    let range_note = match hist.window {
        Some(w) if hist.observed_months > 0 => format!(
            " ({} of 12 months with bills, {} \u{2013} {}).",
            hist.observed_months,
            w.from.month_year(),
            w.to.month_year()
        ),
        _ => ".".to_owned(),
    };
    format!(
        "Your average uses all bills, including loan payments and refunds, in the last 12 full months. Months without bills are left out{range_note}\nTry another amount here. Your bills, budgets and Projections stay the same."
    )
}

/// Three-column headline strip: Scheduled income, Kept/Short over 12 months, Months short.
fn stat_strip(s: &App, k: &Kit, f: &Forecast, layout: crate::ui::Layout, compact: bool) -> El {
    let sym = s.money_fmt();
    let size = if compact { 24.0 } else { layout.size(32.0, 48.0) };
    let (width, rule) = super::months::totals_metrics(k, layout, compact, 3);
    let label = |w: &str| text(w.to_owned()).font(k.ty.ui_medium).color(k.c.text_muted).single_line().truncate();
    let under = |w: String| text(w).font(k.ty.small).color(k.c.text_muted).single_line().truncate();
    let fig_row = |e: El| row().h(if compact { 32.0 } else { layout.size(40.0, 60.0) }).items_center().child(e);
    let dash = || text("\u{2014}").font(theme::display(size)).color(k.c.text_muted);
    let cell = |key: &str, a: El, b: El, c: El, name: String| {
        (if layout.wide() { col().w_full() } else { col().grow(1.0).w(0.0) }).key(key.to_owned()).min_w(0.0).gap(4.0).label(name).child(a).child(fig_row(b)).child(c)
    };

    let pay_words = if f.total_payments == 1 {
        "1 payment".to_owned()
    } else {
        format!("{} payments", f.total_payments)
    };
    let inc_fig = crate::ui::headline(k, f.total_income.abs(), sym, width, size).color(k.c.text_base);
    let col1 = cell(
        "cashflow/ahead/stat-income",
        label("Scheduled income"),
        inc_fig,
        under(pay_words),
        format!("Scheduled income: {}", f.total_income.format(sym)),
    );

    let col2 = match f.total_kept {
        Some(tk) => {
            let short = tk.is_negative();
            let title = if sym.is_hidden() { "Net over 12 months" } else if short { "Short over 12 months" } else { "Kept over 12 months" };
            let ink = if !sym.is_hidden() && tk.is_negative_whole() { crate::ui::loss(k) } else { k.c.text_base };
            let fig = crate::ui::headline(k, tk.abs(), sym, width, size).color(ink);
            cell("cashflow/ahead/stat-kept", label(title), fig, under("After spending".into()), format!("{title}: {}", tk.abs().format(sym)))
        }
        None => cell("cashflow/ahead/stat-kept", label("Kept over 12 months"), dash(), under("Enter spending".into()), "Kept over 12 months: enter spending".into()),
    };

    let col3 = match f.months_short {
        Some(n) => {
            let sub = if sym.is_hidden() { "Out of 12".into() } else { f.single_short_month.map_or_else(|| "Out of 12".into(), |m| format!("{} {}", m.month_long(), m.year())) };
            let shown = if sym.is_hidden() { crate::model::MASK.to_owned() } else { n.to_string() };
            let spoken = if sym.is_hidden() { format!("Months short: {}", crate::model::MASK) } else { format!("Months short: {n} out of 12") };
            cell("cashflow/ahead/stat-short", label("Months short"), text(shown).font(theme::display(size)).color(k.c.text_base), under(sub), spoken)
        }
        None => cell("cashflow/ahead/stat-short", label("Months short"), dash(), under("Enter spending".into()), "Months short: enter spending".into()),
    };

    if layout.wide() {
        return super::months::totals_column(k, layout, "cashflow/ahead/stats", [col1, col2, col3]);
    }
    row().key("cashflow/ahead/stats").w_full().items_stretch().child(col1).child(rule()).child(col2).child(rule()).child(col3)
}
