//! Single-payment edit dialog (`Change one payment`, windows 102, 105, 117) and the
//! `Choose month…` picker for distant months in Upcoming payments.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Select, SelectOption, SelectState};

use super::income::{badge, source_ink, source_order};
use super::receipt_form::date_short;
use crate::app::App;
use crate::model::schedules::{ExceptionUndo, ScheduledOrigin};
use crate::model::{Date, IncomeScheduleId, Money, ReceiptId};
use crate::ui::{AmountDraft, AmountField, DateDraft, DateInput, FormDialog, LabeledInput, TextDraft, icons, theme};

/// Draft for editing a single upcoming payment (windows 102, 105, 117).
#[derive(Clone, Debug)]
pub struct ChangePaymentForm {
    pub schedule: IncomeScheduleId,
    pub nominal: Date,
    pub amount: AmountDraft,
    pub date: DateDraft,
    pub note: TextDraft,
    /// True if this payment already had an exception when the form opened (shows `Use schedule`).
    pub had_exception: bool,
    /// Existing explicit amount override when the form opened (preserved across note-only edits
    /// even if the schedule's regular amount currently equals it, cleared on `Use schedule`).
    pub initial_amount_override: Option<Money>,
    /// Set if the day rolled while the dialog was open and this slot is no longer future.
    pub stale: Option<StalePayment>,
}

impl Default for ChangePaymentForm {
    fn default() -> ChangePaymentForm {
        ChangePaymentForm {
            schedule: IncomeScheduleId::default(),
            nominal: Date::new(2026, 1, 1).unwrap(),
            amount: AmountDraft::default(),
            date: DateDraft::default(),
            note: TextDraft::default(),
            had_exception: false,
            initial_amount_override: None,
            stale: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StalePayment {
    AlreadyInIncome(ReceiptId),
    DatePassed,
}

/// Picker for choosing any future month beyond the 12-month shortcut menu.
#[derive(Clone, Debug, Default)]
pub struct ChooseMonthForm {
    pub year: i32,
    pub month: u32,
    pub month_menu: SelectState,
    pub year_draft: TextDraft,
}

fn form(s: &mut App) -> &mut ChangePaymentForm {
    s.cashflow.change_payment.get_or_insert_with(ChangePaymentForm::default)
}

impl App {
    /// Opens `Change one payment` for `(schedule, nominal)` (windows 102, 105).
    pub fn open_change_payment(&mut self, schedule: IncomeScheduleId, nominal: Date, tx: &mut Tx) {
        if self.read_only() {
            return;
        }
        let Some(sc) = self.data.income_schedule(schedule) else { return };
        let ex = sc.exception(nominal);
        let eff_date = ex.map_or(nominal, |e| e.effective_date());
        let eff_amt = ex.and_then(|e| e.amount).unwrap_or(sc.amount);
        let note = ex.map(|e| e.note.clone()).unwrap_or_default();
        let mut amount = AmountDraft::grouped(Some(eff_amt));
        let n = amount.edit.text.len();
        amount.edit.set_selection(0, n);
        (self.cashflow.schedules_undo, self.cashflow.calendar.undo) = (None, None);
        self.cashflow.change_payment = Some(ChangePaymentForm {
            schedule,
            nominal,
            amount,
            date: DateDraft::new(eff_date),
            note: TextDraft::new(&note),
            had_exception: ex.is_some_and(|e| e.has_changes()),
            initial_amount_override: ex.and_then(|e| e.amount),
            stale: None,
        });
        tx.focus_when_shown("cashflow/payment/amount", true);
    }

    /// Resets the draft fields back to the current schedule's regular terms (window 105).
    pub fn reset_change_payment_draft(&mut self) {
        let today = self.today;
        let Some(f) = &self.cashflow.change_payment else { return };
        let Some(sc) = self.data.income_schedule(f.schedule).cloned() else { return };
        let orig_unavailable = f.nominal <= today
            || sc.processed_through.is_some_and(|pt| f.nominal <= pt)
            || !sc.contains_cadence_slot(f.nominal);
        if orig_unavailable {
            return;
        }
        let f = form(self);
        f.amount = AmountDraft::grouped(Some(sc.amount));
        f.date = DateDraft::new(f.nominal);
        f.note = TextDraft::default();
        f.initial_amount_override = None;
        f.stale = None;
    }

    /// Validates and commits `Change one payment`.
    pub fn submit_change_payment(&mut self, tx: &mut Tx) -> bool {
        if self.read_only() {
            return false;
        }
        let symbol = self.currency_symbol().to_owned();
        let today = self.today;
        let Some((sid, nominal)) = self.cashflow.change_payment.as_ref().map(|f| (f.schedule, f.nominal)) else {
            return false;
        };
        let Some(sc) = self.data.income_schedule(sid).cloned() else {
            self.cashflow.change_payment = None;
            return false;
        };

        // Check if this payment already posted or passed after a day change.
        let origin = ScheduledOrigin { schedule: sid, nominal };
        if let Some(r) = self.data.receipts.iter().find(|r| r.scheduled_origin == Some(origin)) {
            let rid = r.id;
            if let Some(f) = self.cashflow.change_payment.as_mut() {
                f.stale = Some(StalePayment::AlreadyInIncome(rid));
            }
            return false;
        }
        let current_eff = sc.exception(nominal).map_or(nominal, |e| e.effective_date());
        if current_eff <= today || sc.is_consumed_early(nominal) || sc.has_pending(nominal) {
            if let Some(f) = self.cashflow.change_payment.as_mut() {
                f.stale = Some(StalePayment::DatePassed);
            }
            return false;
        }

        let Some(f) = self.cashflow.change_payment.as_mut() else { return false };
        f.stale = None;
        let amount = f.amount.validate(&symbol, false);
        if amount.is_some_and(|a| !a.is_positive()) {
            f.amount.error = Some("Enter a positive amount.".into());
        }
        let date = f.date.validate();
        if let Some(dt) = date {
            if dt <= today {
                f.date.error = Some("Choose a date after today.".into());
            } else if nominal < sc.first_date && dt <= nominal {
                f.date.error = Some(format!("Choose a date after {}.", nominal.short()));
            } else if dt == nominal
                && let Some(pt) = sc.processed_through
                && dt <= pt
            {
                f.date.error = Some(format!("Choose a date after {}.", pt.short()));
            } else if let Some(end) = sc.end_date
                && dt > end
            {
                f.date.error = Some(format!("Choose a date on or before {}.", end.short()));
            } else if sc.has_date_collision(today, nominal, dt) {
                f.date.error = Some("There\u{2019}s already a payment on this date. Choose another date.".into());
            }
        }
        let note = f.note.value().trim().to_owned();
        f.note.error = (note.chars().count() > 240).then(|| "Use at most 240 characters.".into());

        if f.amount.error.is_some() {
            tx.focus("cashflow/payment/amount", true);
            return false;
        }
        if f.date.error.is_some() {
            tx.focus("cashflow/payment/date", true);
            return false;
        }
        if f.note.error.is_some() {
            tx.focus("cashflow/payment/note", true);
            return false;
        }
        let (Some(amount), Some(date)) = (amount, date) else { return false };
        let initial_override = f.initial_amount_override;
        let stored_amount = if amount != sc.amount || initial_override == Some(amount) {
            Some(amount)
        } else {
            None
        };
        let prev_skipped = sc.exception(nominal).is_some_and(|e| e.skipped);
        let prev = self.edit(|d| d.set_occurrence_exception(sid, nominal, Some(date), stored_amount, note, prev_skipped));
        self.cashflow.change_payment = None;

        if let Some(previous) = prev {
            let on_calendar = self.cashflow.view == super::View::Calendar;
            let outside_month = if on_calendar {
                let (cy, cm) = self.calendar_month();
                date.year() != cy || date.month() != cm
            } else {
                self.cashflow.schedules_month.is_some_and(|m| m != date.first_of_month())
            };
            let message = if outside_month {
                format!("Moved {} to {}.", sc.source, date_short(date, today))
            } else if date != nominal {
                format!("Changed {}\u{2019}s {} payment to {}.", sc.source, date_short(nominal, today), date_short(date, today))
            } else {
                format!("Changed {}\u{2019}s {} payment.", sc.source, date_short(nominal, today))
            };
            let undo = ExceptionUndo {
                schedule: sid,
                nominal,
                previous,
                message,
                moved_to: outside_month.then_some(date),
            };
            if on_calendar {
                self.cashflow.calendar.undo = Some(undo);
                self.cashflow.calendar.status = None;
                tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/summary");
                tx.scroll_into_view_in("cashflow/page", "cashflow/calendar/undo-bar");
            } else {
                self.cashflow.schedules_undo = Some(undo);
            }
        }
        true
    }

    pub fn open_choose_month(&mut self) {
        let base = self.cashflow.schedules_month.unwrap_or_else(|| self.today.first_of_month());
        self.cashflow.schedules_choose_month = Some(ChooseMonthForm {
            year: base.year(),
            month: base.month(),
            month_menu: SelectState::default(),
            year_draft: TextDraft::new(&base.year().to_string()),
        });
    }
}

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    change_payment_dialog(s, k, layer);
    choose_month_dialog(s, k, layer);
}

fn change_payment_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.cashflow.change_payment else { return };
    let Some(sc) = s.data.income_schedule(f.schedule) else { return };
    let sym = s.money_fmt();
    let order = source_order(s);
    let ink = source_ink(&order, k, &sc.source);

    // Top tinted inset showing original source, nominal date, and base amount (102, 105).
    let orig = row()
        .key("cashflow/payment/original")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(12.0)
        .items_center()
        .radius(12.0)
        .fill(theme::tint(k))
        .child(badge(k, ink, &sc.source))
        .child(text(sc.source.clone()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).single_line().truncate())
        .child(text(f.nominal.short()).font(k.ty.ui).color(k.c.text_muted))
        .child(text(sc.amount.format(sym)).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base));

    let amt_el = AmountField::new(&f.amount, sym)
        .label("Amount")
        .key("cashflow/payment/amount")
        .select_all_on_focus()
        .build(k, |s: &mut App| &mut form(s).amount);
    let date_el = DateInput::new(&f.date)
        .label("Date")
        .key("cashflow/payment/date")
        .build_with_change_and_submit(
            k,
            layer,
            |s: &mut App| {
                let ui = &mut s.cashflow;
                ui.change_payment.as_mut().map_or(&mut ui.closed_date, |f| &mut f.date)
            },
            |_| {},
            |s, tx| {
                s.submit_change_payment(tx);
            },
        );
    let note_el = LabeledInput::new(&f.note, "Note")
        .placeholder("Optional")
        .key("cashflow/payment/note")
        .build(k, |s: &mut App| &mut form(s).note);

    let next_after = sc.first_nominal_after(f.nominal);
    let info_words = match next_after {
        Some(next) => format!("Only this payment changes. The next one is still {}.", next.short()),
        None => "Only this payment changes.".to_owned(),
    };
    let info_row = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(text(info_words).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0));

    let mut d = FormDialog::new("cashflow/payment", "Change one payment")
        .in_book(s, k)
        .width(456.0)
        .open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "cashflow/payment"))
        .field(orig)
        .field(
            row()
                .w_full()
                .gap(16.0)
                .items_start()
                .child(col().grow(1.0).w(0.0).child(amt_el))
                .child(col().grow(1.0).w(0.0).child(date_el)),
        )
        .field(note_el)
        .field(info_row);

    // Stale edit notice if day rolled while dialog was open.
    if let Some(stale) = &f.stale {
        let stale_el = match stale {
            StalePayment::AlreadyInIncome(rid) => {
                let rid = *rid;
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .role("alert")
                    .child(text("This payment is already in Income.").font(k.ty.small).color(k.c.danger.fg).grow(1.0))
                    .child(
                        crate::ui::buttons::section_action("Show entry")
                            .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                                s.cashflow.change_payment = None;
                                s.show_receipt_in_income(rid, tx);
                            }))
                            .build(k)
                            .key("cashflow/payment/show-entry"),
                    )
            }
            StalePayment::DatePassed => row()
                .w_full()
                .role("alert")
                .child(text("This date has passed. Check Income.").font(k.ty.small).color(k.c.danger.fg)),
        };
        d = d.field(stale_el);
    }

    // Window 105: `Use schedule` action when editing an already-changed payment.
    if f.had_exception {
        let orig_passed = f.nominal <= s.today
            || sc.processed_through.is_some_and(|pt| f.nominal <= pt)
            || !sc.contains_cadence_slot(f.nominal);
        let reset_label = format!("Use schedule for {} on {}", sc.source, f.nominal.short());
        let mut reset_btn = Button::new("Use schedule")
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .icon(&icons::RESET_VALUE)
            .disabled(orig_passed || crate::ui::edits::locked())
            .on_press(|s: &mut App, _: &mut Tx| s.reset_change_payment_draft())
            .build(k)
            .key("cashflow/payment/reset")
            .label(reset_label);
        if orig_passed {
            reset_btn = reset_btn.append_control_description("The original date has passed. Choose a future date.");
        }
        d = d.preview(row().items_center().child(reset_btn));
    }

    d.submit("Save changes", |s: &mut App, tx: &mut Tx| {
        s.submit_change_payment(tx);
    })
    .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.change_payment = None)
    .build(k, layer);
}

fn choose_month_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.cashflow.schedules_choose_month else { return };
    let _looking = crate::ui::edits::looking();
    let months: Vec<SelectOption> = (1u32..=12)
        .map(|m| {
            let d = Date::new(2026, m, 1).unwrap();
            SelectOption::new(m.to_string(), d.month_long())
        })
        .collect();
    let cur = f.month.to_string();
    let month_sel = Select::options("cashflow/schedules/choose-month/month", &months)
        .label("Month")
        .current(Some(&cur))
        .width(180.0)
        .open_state(&f.month_menu, |s: &mut App| {
            &mut s.cashflow.schedules_choose_month.get_or_insert_with(ChooseMonthForm::default).month_menu
        })
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| {
            if let (Some(cm), Ok(m)) = (&mut s.cashflow.schedules_choose_month, id.parse()) {
                cm.month = m;
            }
        })
        .build(k, layer);
    let year_in = LabeledInput::new(&f.year_draft, "Year")
        .key("cashflow/schedules/choose-month/year")
        .build(k, |s: &mut App| {
            &mut s.cashflow.schedules_choose_month.get_or_insert_with(ChooseMonthForm::default).year_draft
        });
    FormDialog::new("cashflow/schedules/choose-month", "Choose month")
        .in_book(s, k)
        .width(400.0)
        .open(true)
        .only_looks()
        .field(
            row()
                .w_full()
                .gap(16.0)
                .items_start()
                .child(col().grow(1.0).w(0.0).child(rune_kit::Field::new().label("Month").control(month_sel).build(k)))
                .child(col().grow(1.0).w(0.0).child(year_in)),
        )
        .submit("Show month", |s: &mut App, tx: &mut Tx| {
            let Some(cm) = &mut s.cashflow.schedules_choose_month else { return };
            let Ok(y) = cm.year_draft.value().parse::<i32>() else {
                cm.year_draft.error = Some("Enter a year from 1 to 9999.".into());
                return;
            };
            let Some(first) = Date::new(y, cm.month, 1).filter(|d| (1..=9999).contains(&d.year())) else {
                cm.year_draft.error = Some("Enter a year from 1 to 9999.".into());
                return;
            };
            let had_drill = s.cashflow.schedules_drill.is_some();
            s.cashflow.schedules_month = Some(first);
            s.cashflow.schedules_drill = None;
            s.cashflow.schedules_choose_month = None;
            if had_drill {
                s.land_switch(tx);
            }
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.schedules_choose_month = None)
        .build(k, layer);
}
