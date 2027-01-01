//! Confirmation dialogs for income schedules:
//! - Window 96: `Record a second payment?` (manual entry already on today when creating a schedule)
//! - Window 107: `Remove this skip?` / `Remove changes to {n} payments?` (orphaned exceptions)
//! - Window 108: `Delete {source}’s schedule?`
//! - Pending match review (colliding scheduled payments held on return)

use rune::{El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Dialog, Kit};

use super::receipt_form::date_short;
use crate::app::{App, Route};
use crate::model::schedules_due::PendingResolution;
use crate::ui::ConfirmDialog;

impl App {
    /// Commits a schedule edit after the user confirms removing orphaned exceptions (107).
    /// Re-validates against the current calendar date so a dialog held across midnight never
    /// back-fills elapsed dates.
    pub fn confirm_schedule_orphans(&mut self, tx: &mut Tx) {
        let Some(c) = self.cashflow.schedule_orphans.take() else { return };
        let today = self.today;
        let Some(live) = self.data.income_schedule(c.schedule).cloned() else { return };
        let resuming_ended = live.end_date.is_some_and(|e| e < today)
            && c.input.end_date.is_none_or(|ed| ed >= today);
        if c.phase_changed || resuming_ended {
            if c.input.first_date <= today {
                if let Some(f) = self.cashflow.schedule_form.as_mut() {
                    f.first_date.error = Some("Choose a date after today.".into());
                }
                tx.focus("cashflow/schedule/first-date", true);
                return;
            }
            if let Some(pt) = live.processed_through
                && c.input.first_date <= pt
            {
                if let Some(f) = self.cashflow.schedule_form.as_mut() {
                    f.first_date.error = Some(format!("Choose a date after {}.", pt.short()));
                }
                tx.focus("cashflow/schedule/first-date", true);
                return;
            }
            if self.due_check_pending && live.has_unskipped_due_payment(today) {
                if let Some(f) = self.cashflow.schedule_form.as_mut() {
                    f.first_date.error = Some("Finish saving pending payments before changing dates.".into());
                }
                tx.focus("cashflow/schedule/first-date", true);
                return;
            }
            if live.is_consumed_early(c.input.first_date)
                || self.data.receipts.iter().any(|r| {
                    r.scheduled_origin
                        == Some(crate::model::schedules::ScheduledOrigin {
                            schedule: live.id,
                            nominal: c.input.first_date,
                        })
                })
            {
                if let Some(f) = self.cashflow.schedule_form.as_mut() {
                    f.first_date.error = Some("That date was already recorded for this schedule. Choose a later date.".into());
                }
                tx.focus("cashflow/schedule/first-date", true);
                return;
            }
        }
        if let Some(ed) = c.input.end_date
            && live.end_date != Some(ed)
            && ed < today
        {
            if let Some(f) = self.cashflow.schedule_form.as_mut() {
                f.end_date.error = Some("Choose today or later.".into());
            }
            tx.focus("cashflow/schedule/end-date", true);
            return;
        }
        if self.due_check_pending && live.has_unskipped_due_payment(today) {
            if c.input.end_date != live.end_date {
                let focus_key = if let Some(f) = self.cashflow.schedule_form.as_mut() {
                    f.end_date.error = Some("Finish saving pending payments before changing the end date.".into());
                    if f.has_end { "cashflow/schedule/end-date" } else { "cashflow/schedule/has-end" }
                } else {
                    "cashflow/schedule/end-date"
                };
                tx.focus(focus_key, true);
                return;
            }
            if c.input.source.trim() != live.source.trim() {
                if let Some(f) = self.cashflow.schedule_form.as_mut() {
                    f.source.error = Some("Finish saving pending payments before changing this schedule.".into());
                }
                tx.focus("cashflow/schedule/source", true);
                return;
            }
            if c.input.amount != live.amount {
                if let Some(f) = self.cashflow.schedule_form.as_mut() {
                    f.amount.error = Some("Finish saving pending payments before changing this schedule.".into());
                }
                tx.focus("cashflow/schedule/amount", true);
                return;
            }
        }
        let (fresh_updated, fresh_orphans) = live.preview_edit_with_phase(today, &c.input, c.phase_changed);
        // If anything NEW would now be orphaned since the dialog opened, re-confirm first.
        let has_new_orphan = fresh_orphans
            .iter()
            .any(|fo| !c.orphaned.iter().any(|old| old.nominal == fo.nominal));
        if has_new_orphan {
            self.cashflow.schedule_orphans = Some(super::schedule_form::OrphanConfirm {
                schedule: c.schedule,
                input: c.input,
                phase_changed: c.phase_changed,
                updated: fresh_updated,
                orphaned: fresh_orphans,
            });
            return;
        }
        self.edit(|d| d.apply_schedule_edit(fresh_updated));
        self.finish_schedule_save(tx);
    }

    /// Commits creating a schedule due today with Keep one (`record_both = false`) or Record both (96).
    pub fn confirm_today_duplicate(&mut self, record_both: bool, tx: &mut Tx) {
        let Some(mut dup) = self.cashflow.schedule_today_dup.take() else { return };
        let today = self.today;
        if dup.input.first_date < today {
            if let Some(f) = self.cashflow.schedule_form.as_mut() {
                f.first_date.error = Some("Choose today or later.".into());
            }
            tx.focus("cashflow/schedule/first-date", true);
            return;
        }
        let current = self.data.matching_receipts_on(dup.input.first_date, &dup.input.source);
        // Recheck candidates on confirmation (HANDOFF: if all candidates disappeared, ask first).
        if current.is_empty() && !dup.gone_confirm {
            dup.gone_confirm = true;
            self.cashflow.schedule_today_dup = Some(dup);
            return;
        }
        let keep_one = !record_both && !dup.gone_confirm;
        let (_, outcome) = self.edit(|d| d.create_income_schedule(dup.input, today, keep_one, record_both));
        if !outcome.recorded.is_empty() || outcome.new_pending > 0 || !outcome.invalid_schedules.is_empty() {
            self.record_due_outcome(&outcome.recorded, outcome.new_pending > 0, outcome.invalid_schedules);
        }
        self.finish_schedule_save(tx);
    }

    /// Deletes a schedule and all future exceptions/pending matches (past receipts stay, 108).
    /// Refuses while a due unskipped payment is deferred under `due_check_pending`.
    pub fn confirm_delete_schedule(&mut self) {
        let Some(id) = self.cashflow.schedule_delete else { return };
        if self.due_check_pending
            && self
                .data
                .income_schedule(id)
                .is_some_and(|sc| sc.has_unskipped_due_payment(self.today))
        {
            return;
        }
        self.cashflow.schedule_delete = None;
        self.edit(|d| d.delete_income_schedule(id));
        self.cashflow.schedule_form = None;
        (self.cashflow.schedules_undo, self.cashflow.calendar.undo) = (None, None);
        self.prune_schedules_source_filter();
    }

    /// Opens the chronological pending-match review dialog.
    pub fn open_pending_match_review(&mut self) {
        if self.read_only() {
            return;
        }
        self.route = Route::CashFlow;
        self.set_cashflow_view(super::View::Schedules);
        if let Some((sid, m)) = self.data.all_pending_matches().into_iter().next() {
            let gone = self.data.matching_receipts_on(m.date, &m.source).is_empty();
            self.cashflow.pending_review = Some(super::schedule_form::PendingReview {
                schedule: sid,
                nominal: m.nominal,
                gone_confirm: gone,
            });
        }
    }

    /// Resolves the currently reviewed pending match and advances to the next one if any.
    pub fn resolve_pending_review(&mut self, res: PendingResolution) {
        let Some(mut pr) = self.cashflow.pending_review.take() else { return };
        let Some(item) = self
            .data
            .income_schedule(pr.schedule)
            .and_then(|sc| sc.pending_matches.iter().find(|m| m.nominal == pr.nominal))
            .cloned()
        else {
            return;
        };
        let today = self.today;
        if res == PendingResolution::RecordBoth && item.date > today {
            self.cashflow.pending_review = Some(pr);
            return;
        }
        let current = self.data.matching_receipts_on(item.date, &item.source);
        if current.is_empty() && !pr.gone_confirm && res != PendingResolution::SkipOnce {
            pr.gone_confirm = true;
            self.cashflow.pending_review = Some(pr);
            return;
        }
        let added = self.edit(|d| d.resolve_pending_match(pr.schedule, pr.nominal, res, today)).flatten();
        if let Some(rid) = added {
            self.record_due_outcome(&[rid], false, Vec::new());
        }
        // Advance to next pending match if any remain.
        if let Some((sid, next)) = self.data.all_pending_matches().into_iter().next() {
            let gone = self.data.matching_receipts_on(next.date, &next.source).is_empty();
            self.cashflow.pending_review = Some(super::schedule_form::PendingReview {
                schedule: sid,
                nominal: next.nominal,
                gone_confirm: gone,
            });
        } else if let Some(n) = &mut self.cashflow.recorded_notice {
            n.show_pending = false;
            if n.is_empty(&self.data) {
                self.cashflow.recorded_notice = None;
            }
        }
    }
}

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    today_duplicate_dialog(s, k, layer);
    orphan_confirm_dialog(s, k, layer);
    delete_schedule_dialog(s, k, layer);
    pending_review_dialog(s, k, layer);
}

/// Window 96: Manual receipt entered first on today; Keep one vs Record both, Escape returns to draft.
fn today_duplicate_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(dup) = &s.cashflow.schedule_today_dup else { return };
    let sym = s.money_fmt();
    if dup.gone_confirm {
        let mut d = ConfirmDialog::new("cashflow/schedule/today-gone", "The earlier entry is gone. Record this payment?",
            format!("{} \u{b7} {} \u{b7} {}", dup.input.source, dup.input.first_date.short(), dup.input.amount.format(sym)))
            .width(420.0).open(true).plain().cancel_is_default();
        if let Some(b) = crate::ui::privacy::dialog_notice(s, k, "cashflow/schedule/today-gone") { d = d.body(b); }
        d.confirm("Record payment", |s: &mut App, tx: &mut Tx| s.confirm_today_duplicate(true, tx))
            .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.schedule_today_dup = None).build(k, layer);
        return;
    }
    let date_str = dup.input.first_date.short();
    let sched_amt = dup.input.amount.format(sym);
    let words = if dup.existing_amounts.len() == 1 {
        let actual = dup.existing_amounts[0];
        if actual == dup.input.amount {
            format!(
                "You entered {} for {} on {}. The schedule starts today for the same amount. Keep one entry or add another?",
                actual.format(sym),
                dup.input.source,
                date_str
            )
        } else {
            format!(
                "You entered {} for {} on {}. The schedule starts today for {}. Keep one entry or add another?",
                actual.format(sym),
                dup.input.source,
                date_str,
                sched_amt
            )
        }
    } else {
        let list = dup.existing_amounts.iter().map(|m| m.format(sym)).collect::<Vec<_>>().join(", ");
        format!(
            "You already have entries ({list}) for {} on {}. The schedule starts today for {sched_amt}. Keep existing entries or add another?",
            dup.input.source,
            date_str
        )
    };
    // Separate Escape/scrim (returns to unsaved draft) from Keep one (saves schedule consuming today)!
    let keep = Button::new("Keep one")
        .variant(ButtonVariant::Neutral)
        .disabled(crate::ui::edits::locked())
        .on_press(|s: &mut App, tx: &mut Tx| s.confirm_today_duplicate(false, tx))
        .build(k)
        .default_button()
        .key("cashflow/schedule/today-dup/keep");
    let both = crate::ui::buttons::build_danger_solid(
        Button::new("Record both")
            .disabled(crate::ui::edits::locked())
            .on_press(|s: &mut App, tx: &mut Tx| s.confirm_today_duplicate(true, tx)),
        k,
    )
    .key("cashflow/schedule/today-dup/both");
    let mut d = Dialog::new("cashflow/schedule/today-dup", "Record a second payment?")
        .description(words).open(true).width(442.0).fit().close_button(false)
        .footer(row().gap(8.0).child(keep).child(both)).on_close(|s: &mut App| s.cashflow.schedule_today_dup = None);
    if let Some(b) = crate::ui::privacy::dialog_notice(s, k, "cashflow/schedule/today-dup") { d = d.body_padded(true).child(b); }
    d.build(k, layer);
}

/// Window 107: Confirm removing orphaned exceptions when changing schedule dates/cadence/end.
fn orphan_confirm_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(c) = &s.cashflow.schedule_orphans else { return };
    let sym = s.money_fmt();
    let source = &c.updated.source;
    if c.orphaned.len() == 1 && c.orphaned[0].skipped {
        let o = &c.orphaned[0];
        let words = match o.replacement {
            Some((rep_date, rep_amt)) if rep_date == o.nominal => {
                if o.effective != o.nominal && c.updated.contains_cadence_slot(o.effective) {
                    format!(
                        "{source}\u{2019}s new schedule already has a payment on {}. The moved skip will be removed, and the regular {} payment of {} will be recorded instead. Earlier income won\u{2019}t change.",
                        o.effective.short(),
                        date_short(rep_date, s.today),
                        rep_amt.format(sym)
                    )
                } else {
                    format!(
                        "{source}\u{2019}s new dates no longer include {}. The regular {} payment of {} will be recorded instead. Earlier income won\u{2019}t change.",
                        o.effective.short(),
                        date_short(rep_date, s.today),
                        rep_amt.format(sym)
                    )
                }
            }
            Some((rep_date, rep_amt)) => format!(
                "{source}\u{2019}s new dates no longer include {}. The {} payment of {} will be recorded instead. Earlier income won\u{2019}t change.",
                o.nominal.short(),
                date_short(rep_date, s.today),
                rep_amt.format(sym)
            ),
            None if o.effective != o.nominal && c.updated.contains_cadence_slot(o.effective) => format!(
                "{source}\u{2019}s new schedule already has a payment on {}. That moved skip will be removed. Earlier income won\u{2019}t change.",
                o.effective.short(),
            ),
            None => {
                let omitted = if o.effective != o.nominal { o.effective.short() } else { o.nominal.short() };
                format!(
                    "{source}\u{2019}s new dates no longer include {omitted}. That skip will be removed. Earlier income won\u{2019}t change.",
                )
            }
        };
        let mut d = ConfirmDialog::new("cashflow/schedule/orphans", "Remove this skip?", words).width(448.0).open(true).cancel_is_default();
        if o.replacement.is_some()
            && let Some(b) = crate::ui::privacy::dialog_notice(s, k, "cashflow/schedule/orphans")
        {
            d = d.body(b);
        }
        d.confirm("Save changes", |s: &mut App, tx: &mut Tx| s.confirm_schedule_orphans(tx))
            .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.schedule_orphans = None).build(k, layer);
        return;
    }
    let n = c.orphaned.len();
    let title = if n == 1 {
        "Remove changes to 1 payment?".to_owned()
    } else {
        format!("Remove changes to {n} payments?")
    };
    let mut list = col().w_full().gap(4.0);
    for o in &c.orphaned {
        let mut parts = Vec::new();
        if o.effective != o.nominal {
            parts.push(format!("{} \u{2192} {}", o.nominal.short(), o.effective.short()));
        } else {
            parts.push(o.nominal.short());
        }
        if o.amount != o.base_amount {
            parts.push(o.amount.format(sym));
        }
        if o.skipped {
            parts.push("Skipped".into());
        }
        list = list.child(text(parts.join(" \u{b7} ")).font(k.ty.ui).color(k.c.text_base));
    }
    let body = k.scroll_bar(
        col()
            .key("cashflow/schedule/orphans-scroll")
            .w_full()
            .max_h(160.0)
            .scroll(rune::ScrollSpec::default())
            .child(list),
    );
    let any_collision = c
        .orphaned
        .iter()
        .any(|o| o.effective != o.nominal && c.updated.contains_cadence_slot(o.effective));
    let returning = c
        .orphaned
        .iter()
        .filter(|o| {
            o.skipped
                && o.replacement
                    .is_some_and(|(d, _)| d == o.nominal || (o.effective != o.nominal && d == o.effective))
        })
        .count();
    let mut desc = if any_collision {
        "The updated schedule conflicts with these changes. Their changes and skips will be removed.".to_owned()
    } else {
        "The new schedule leaves out these dates. Their changes and skips will be removed.".to_owned()
    };
    if returning == 1 {
        desc.push_str(" 1 skipped payment will return as a regular scheduled payment.");
    } else if returning > 1 {
        desc.push_str(&format!(" {returning} skipped payments will return as regular scheduled payments."));
    }
    desc.push_str(" Recorded income will stay in Income.");
    let body = match crate::ui::privacy::dialog_notice(s, k, "cashflow/schedule/orphans") {
        Some(bar) => col().w_full().gap(12.0).child(bar).child(body),
        None => body,
    };
    ConfirmDialog::new("cashflow/schedule/orphans", title, desc).width(448.0).open(true).cancel_is_default().body(body)
        .confirm("Save changes", |s: &mut App, tx: &mut Tx| s.confirm_schedule_orphans(tx))
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.schedule_orphans = None).build(k, layer);
}

/// Window 108: Delete {source}’s schedule?
fn delete_schedule_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(sc) = s.cashflow.schedule_delete.and_then(|id| s.data.income_schedule(id)) else { return };
    let future_ex: Vec<_> = sc.exceptions.iter().filter(|e| e.effective_date() > s.today).collect();
    let pending = sc.pending_matches.len();
    let mut words = if future_ex.is_empty() {
        "All future payments from this schedule will be removed. Every entry already in Income will stay there.".to_owned()
    } else if future_ex.len() == 1 {
        let ex = future_ex[0];
        let kind = if ex.skipped { "skip" } else { "change" };
        format!(
            "All future payments from this schedule and the {} {kind} will be removed. Every entry already in Income will stay there.",
            date_short(ex.effective_date(), s.today)
        )
    } else {
        format!(
            "All future payments from this schedule and {} upcoming changes or skips will be removed. Every entry already in Income will stay there.",
            future_ex.len()
        )
    };
    if pending > 0 {
        let p = if pending == 1 {
            " 1 pending duplicate review will also be cleared.".to_owned()
        } else {
            format!(" {pending} pending duplicate reviews will also be cleared.")
        };
        words.push_str(&p);
    }
    let deferred_due = s.due_check_pending && sc.has_unskipped_due_payment(s.today);
    if deferred_due {
        let ok = Button::new("OK")
            .variant(ButtonVariant::Neutral)
            .on_press(|s: &mut App, _: &mut Tx| s.cashflow.schedule_delete = None)
            .build(k)
            .default_button()
            .key("cashflow/schedule/delete-confirm/ok");
        Dialog::new("cashflow/schedule/delete-confirm", format!("Delete {}\u{2019}s schedule?", sc.source))
            .description("Finish saving pending payments before deleting this schedule so today\u{2019}s payment isn\u{2019}t lost.")
            .open(true)
            .width(448.0)
            .fit()
            .close_button(false)
            .footer(row().justify_end().child(ok))
            .on_close(|s: &mut App| s.cashflow.schedule_delete = None)
            .build(k, layer);
        return;
    }
    ConfirmDialog::new("cashflow/schedule/delete-confirm", format!("Delete {}\u{2019}s schedule?", sc.source), words)
        .width(448.0)
        .open(true)
        .cancel_is_default()
        .confirm("Delete schedule", |s: &mut App, _: &mut Tx| s.confirm_delete_schedule())
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.schedule_delete = None)
        .build(k, layer);
}

/// Pending match review (colliding scheduled payments held on return).
fn pending_review_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(pr) = &s.cashflow.pending_review else { return };
    if s.data.duplicate_schedule_ids().contains(&pr.schedule) {
        return;
    }
    let Some(item) = s
        .data
        .income_schedule(pr.schedule)
        .filter(|sc| sc.is_valid())
        .and_then(|sc| sc.pending_matches.iter().find(|m| m.nominal == pr.nominal))
        .filter(|m| m.amount.is_positive() && !m.source.trim().is_empty())
    else {
        return;
    };
    let sym = s.money_fmt();
    let future_blocked = item.date > s.today;
    let existing = s.data.matching_receipts_on(item.date, &item.source);
    if (pr.gone_confirm || existing.is_empty()) && !future_blocked {
        let skip = Button::new("Skip once")
            .variant(ButtonVariant::Neutral)
            .disabled(crate::ui::edits::locked())
            .on_press(|s: &mut App, _: &mut Tx| s.resolve_pending_review(PendingResolution::SkipOnce))
            .build(k)
            .key("cashflow/schedule/pending-gone/skip");
        let cancel = Button::new("Cancel")
            .variant(ButtonVariant::Neutral)
            .on_press(|s: &mut App, _: &mut Tx| s.cashflow.pending_review = None)
            .build(k)
            .default_button()
            .key("cashflow/schedule/pending-gone/cancel");
        let record = crate::ui::buttons::primary("Record payment")
            .disabled(crate::ui::edits::locked())
            .on_press(|s: &mut App, _: &mut Tx| {
                if let Some(p) = &mut s.cashflow.pending_review {
                    p.gone_confirm = true;
                }
                s.resolve_pending_review(PendingResolution::RecordBoth);
            })
            .build(k)
            .key("cashflow/schedule/pending-gone/confirm");
        let mut d = Dialog::new("cashflow/schedule/pending-gone", "The earlier entry is gone. Record this payment?")
            .description(format!("{} \u{b7} {} \u{b7} {}", item.source, item.date.short(), item.amount.format(sym)))
            .open(true).width(440.0).fit().close_button(false)
            .footer(row().w_full().gap(8.0).items_center().child(skip).child(rune::el().grow(1.0)).child(cancel).child(record))
            .on_close(|s: &mut App| s.cashflow.pending_review = None);
        if let Some(b) = crate::ui::privacy::dialog_notice(s, k, "cashflow/schedule/pending-gone") { d = d.body_padded(true).child(b); }
        d.build(k, layer);
        return;
    }
    let date_str = item.date.short();
    let sched_amt = item.amount.format(sym);
    let words = if future_blocked {
        format!(
            "This held payment for {} on {} hasn\u{2019}t arrived yet on today\u{2019}s clock. Wait until that date arrives, or keep the existing entry.",
            item.source, date_str
        )
    } else if existing.len() == 1 {
        let actual = existing[0].amount;
        if actual == item.amount {
            format!(
                "You entered {} for {} on {}. The schedule was due on {} for the same amount. Keep one entry or add another?",
                actual.format(sym), item.source, date_str, date_str
            )
        } else {
            format!(
                "You entered {} for {} on {}. The schedule was due on {} for {}. Keep one entry or add another?",
                actual.format(sym), item.source, date_str, date_str, sched_amt
            )
        }
    } else {
        let list = existing.iter().map(|r| r.amount.format(sym)).collect::<Vec<_>>().join(", ");
        format!(
            "Income has entries ({list}) for {} on {}. The schedule was due on {} for {sched_amt}. Keep existing entries or add another?",
            item.source, date_str, date_str
        )
    };
    let skip = Button::new("Skip once")
        .variant(ButtonVariant::Neutral)
        .disabled(crate::ui::edits::locked())
        .on_press(|s: &mut App, _: &mut Tx| s.resolve_pending_review(PendingResolution::SkipOnce))
        .build(k)
        .key("cashflow/schedule/pending/skip");
    let keep = Button::new("Keep one")
        .variant(ButtonVariant::Neutral)
        .disabled(crate::ui::edits::locked())
        .on_press(|s: &mut App, _: &mut Tx| s.resolve_pending_review(PendingResolution::KeepOne))
        .build(k)
        .default_button()
        .key("cashflow/schedule/pending/keep");
    let both = crate::ui::buttons::build_danger_solid(
        Button::new("Record both")
            .disabled(crate::ui::edits::locked() || future_blocked)
            .on_press(|s: &mut App, _: &mut Tx| s.resolve_pending_review(PendingResolution::RecordBoth)),
        k,
    )
    .key("cashflow/schedule/pending/both");
    let mut d = Dialog::new("cashflow/schedule/pending", "Record a second payment?")
        .description(words).open(true).width(448.0).fit().close_button(false)
        .footer(row().w_full().gap(8.0).items_center().child(skip).child(rune::el().grow(1.0)).child(keep).child(both))
        .on_close(|s: &mut App| s.cashflow.pending_review = None);
    if let Some(b) = crate::ui::privacy::dialog_notice(s, k, "cashflow/schedule/pending") { d = d.body_padded(true).child(b); }
    d.build(k, layer);
}
