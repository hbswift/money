//! Due-payment processing and the quiet inline recording status strip (windows 89, 90, 91).
//!
//! Runs deterministically only for an open, writable, unlocked book on real foreground
//! triggers (`App::open_book`, `App::roll_date`, returning to the foreground, or saving a
//! schedule starting today). Never runs in headless scenes, locked books, or read-only
//! newer-Money books.

use rune::{El, Tx, col, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use crate::app::{App, Route};
use crate::model::{IncomeScheduleId, ReceiptId};
use crate::ui::{icons, theme};

/// Session-only notice for scheduled payments recorded or needing attention.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecordedNotice {
    /// Unreviewed receipt ids recorded from schedules in this session (combined across runs).
    pub ids: Vec<ReceiptId>,
    /// Whether the pending-conflict prompt is shown in the top notice area.
    pub show_pending: bool,
    /// Invalid loaded schedules that were skipped safely.
    pub invalid: Vec<(IncomeScheduleId, String)>,
}

impl RecordedNotice {
    pub fn is_empty(&self, data: &crate::model::Data) -> bool {
        !self.has_recorded(data) && !self.has_pending(data) && self.live_invalid(data).is_empty()
    }

    pub fn live_invalid(&self, data: &crate::model::Data) -> Vec<(IncomeScheduleId, String, bool)> {
        if self.invalid.is_empty() {
            return Vec::new();
        }
        let dup_ids = data.duplicate_schedule_ids();
        data.income_schedules
            .iter()
            .filter(|sc| {
                (!sc.is_valid() || dup_ids.contains(&sc.id))
                    && self.invalid.iter().any(|(id, _)| *id == sc.id)
            })
            .map(|sc| (sc.id, sc.source.clone(), dup_ids.contains(&sc.id)))
            .collect()
    }

    pub fn surviving_ids(&self, data: &crate::model::Data) -> Vec<ReceiptId> {
        self.ids.iter().copied().filter(|id| data.receipt(*id).is_some()).collect()
    }

    pub fn has_recorded(&self, data: &crate::model::Data) -> bool {
        self.ids.iter().any(|id| data.receipt(*id).is_some())
    }

    pub fn has_pending(&self, data: &crate::model::Data) -> bool {
        self.show_pending && !data.all_pending_matches().is_empty()
    }
}

impl App {
    /// Runs deterministic due-payment recording for the open book if it is unlocked and
    /// writable. Returns whether any change occurred.
    pub fn run_due_schedules(&mut self) -> bool {
        if self.book.is_none() || self.read_only() || self.books.newer.is_some() {
            self.due_check_pending = false;
            return false;
        }
        if !self.window_focused
            || self.cover_book()
            || self.books.locked.is_some()
            || self.books.system_lock
            || self.books.idle_due
            || self.books.lock_refused.is_some()
            || self.changing_book()
            || self.exit.pending()
            || self.security().is_some_and(|sec| sec.expired(self.vault_now(), self.books.lock_after))
        {
            self.due_check_pending = true;
            return false;
        }
        self.due_check_pending = false;
        // Check invalid or colliding-ID schedules without dirtying the book.
        let dup_ids = self.data.duplicate_schedule_ids();
        let invalid: Vec<(IncomeScheduleId, String)> = self
            .data
            .income_schedules
            .iter()
            .filter(|sc| !sc.is_valid() || dup_ids.contains(&sc.id))
            .map(|sc| (sc.id, sc.source.clone()))
            .collect();
        if !invalid.is_empty() {
            let notice = self.cashflow.recorded_notice.get_or_insert_with(RecordedNotice::default);
            notice.invalid = invalid;
        }
        let today = self.today;
        if !self.data.has_due_schedule_work(today) {
            return false;
        }
        // Due processing clears any in-session Undo for a single upcoming change/skip.
        self.cashflow.schedules_undo = None;
        let outcome = self.edit(|d| d.process_due_schedules(today));
        if !outcome.recorded.is_empty() || outcome.new_pending > 0 || !outcome.invalid_schedules.is_empty() {
            self.record_due_outcome(&outcome.recorded, outcome.new_pending > 0, outcome.invalid_schedules);
        }
        outcome.changed
    }

    /// Combines newly recorded receipts / pending conflicts into the session notice.
    pub fn record_due_outcome(
        &mut self,
        recorded: &[ReceiptId],
        has_new_pending: bool,
        invalid: Vec<(IncomeScheduleId, String)>,
    ) {
        if recorded.is_empty() && !has_new_pending && invalid.is_empty() {
            return;
        }
        let notice = self.cashflow.recorded_notice.get_or_insert_with(RecordedNotice::default);
        for &id in recorded {
            if !notice.ids.contains(&id) {
                notice.ids.push(id);
            }
        }
        if has_new_pending {
            notice.show_pending = true;
        }
        if !invalid.is_empty() {
            notice.invalid = invalid;
        }
    }

    /// Opens the batch review view on Cash flow › Income (window 91).
    pub fn open_recorded_review(&mut self, tx: &mut Tx) {
        let Some(ids) = self.cashflow.recorded_notice.as_ref().map(|n| n.surviving_ids(&self.data)) else {
            return;
        };
        if ids.is_empty() {
            if let Some(n) = &mut self.cashflow.recorded_notice {
                n.ids.clear();
                if n.is_empty(&self.data) {
                    self.cashflow.recorded_notice = None;
                }
            }
            return;
        }
        // Save current Income filters so Done / leaving review restores them.
        if self.cashflow.review_batch.is_none() {
            self.cashflow.review_saved = Some(super::ReviewSaved {
                period: self.cashflow.period,
                source: self.cashflow.source.clone(),
                drill: self.cashflow.drill.clone(),
            });
        }
        self.route = Route::CashFlow;
        self.set_cashflow_view(super::View::Income);
        self.cashflow.review_batch = Some(ids.clone());
        self.cashflow.review_empty_status = None;
        self.cashflow.drill = None;
        if let Some(n) = &mut self.cashflow.recorded_notice {
            n.ids.clear();
            if n.is_empty(&self.data) {
                self.cashflow.recorded_notice = None;
            }
        }
        if ids.len() == 1 {
            tx.focus_when_shown(format!("cashflow/receipt-{}", ids[0]), false);
        }
    }

    /// Ends the temporary `Just recorded` review batch and restores prior Income filters.
    pub fn end_recorded_review(&mut self, empty_status: Option<String>) {
        self.cashflow.review_batch = None;
        if let Some(saved) = self.cashflow.review_saved.take() {
            self.cashflow.period = saved.period;
            self.cashflow.source = saved.source;
            self.cashflow.drill = saved.drill;
        }
        self.cashflow.review_empty_status = empty_status;
    }

    /// Dismisses only the recording notice; receipts, their `From schedule` marks, and any
    /// concurrent pending-match or invalid-schedule alerts stay.
    pub fn dismiss_recorded_notice(&mut self) {
        if let Some(n) = &mut self.cashflow.recorded_notice {
            n.ids.clear();
            if n.is_empty(&self.data) {
                self.cashflow.recorded_notice = None;
            }
        }
    }
}

/// The quiet inline notice strip shown directly under the toolbar/view row on any open
/// screen (windows 89, 90). Yields to critical save errors and never overlays a modal.
pub fn notice_strip(s: &App, k: &Kit, compact: bool) -> Option<El> {
    if s.save_error.is_some()
        || s.books.locked.is_some()
        || s.books.newer.is_some()
        || s.book.is_none()
        || s.cashflow.review_batch.is_some()
        || crate::menu::dialog_open(s)
    {
        return None;
    }
    let notice = s.cashflow.recorded_notice.as_ref()?;
    let surviving = notice.surviving_ids(&s.data);
    let pending_count = if notice.show_pending { s.data.all_pending_matches().len() } else { 0 };
    let width = theme::PAGE_MAX_W - 2.0 * theme::PAGE_PAD;
    let pad_y = if compact { 7.0 } else { 11.0 };
    let pad_x = if compact { 10.0 } else { 13.0 };

    let mut strips: Vec<El> = Vec::new();
    if !surviving.is_empty() {
        let n = surviving.len();
        let title = if n == 1 {
            match s.data.receipt(surviving[0]) {
                Some(r) if r.source_label().chars().count() <= 28 => {
                    format!("Recorded {}\u{2019}s {} payment", r.source_label(), r.amount.format(s.symbol()))
                }
                _ => "Recorded 1 payment from a schedule".to_owned(),
            }
        } else {
            format!("Recorded {n} payments from schedules")
        };
        let review_label = format!("Review {n} {} recorded from schedules", if n == 1 { "payment" } else { "payments" });
        let review = Button::new("Review income")
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .on_press(crate::instant::switching(|s: &mut App, tx: &mut Tx| s.open_recorded_review(tx)))
            .build(k)
            .key("cashflow/recorded/review")
            .label(review_label);
        let dismiss = Button::new("Dismiss")
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .on_press(|s: &mut App, _: &mut Tx| s.dismiss_recorded_notice())
            .build(k)
            .key("cashflow/recorded/dismiss");
        strips.push(
            row()
                .key("cashflow/recorded")
                .w_full()
                .max_w(width)
                .gap(10.0)
                .px(pad_x)
                .py(pad_y)
                .items_center()
                .flex_wrap()
                .radius(10.0)
                .fill(theme::tint(k))
                .border(1.0, k.c.border_weak)
                .role("status")
                .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
                .child(
                    col()
                        .grow(1.0)
                        .w(0.0)
                        .min_w(180.0)
                        .gap(1.0)
                        .child(text(title).font(k.ty.ui_medium).color(k.c.text_base).wrap())
                        .child(
                            text("Check that the money arrived. You can edit or delete each entry.")
                                .font(k.ty.small)
                                .color(k.c.text_muted)
                                .wrap(),
                        ),
                )
                .child(row().gap(6.0).items_center().child(review).child(dismiss)),
        );
    }
    if pending_count > 0 {
        let words = if pending_count == 1 {
            "1 scheduled payment may already be in Income.".to_owned()
        } else {
            format!("{pending_count} scheduled payments may already be in Income.")
        };
        let review = Button::new("Review\u{2026}")
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| s.open_pending_match_review()))
            .build(k)
            .key("cashflow/pending-notice/review");
        let dismiss = Button::new("Dismiss")
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .on_press(|s: &mut App, _: &mut Tx| {
                if let Some(n) = &mut s.cashflow.recorded_notice {
                    n.show_pending = false;
                    if n.is_empty(&s.data) {
                        s.cashflow.recorded_notice = None;
                    }
                }
            })
            .build(k)
            .key("cashflow/pending-notice/dismiss");
        strips.push(
            row()
                .key("cashflow/pending-notice")
                .w_full()
                .max_w(width)
                .gap(10.0)
                .px(pad_x)
                .py(pad_y)
                .items_center()
                .flex_wrap()
                .radius(10.0)
                .fill(theme::tint(k))
                .border(1.0, k.c.border_weak)
                .role("status")
                .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
                .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(180.0))
                .child(row().gap(6.0).items_center().child(review).child(dismiss)),
        );
    }
    if let Some((sid, src, is_dup)) = notice.live_invalid(&s.data).into_iter().next() {
        let label = if src.trim().is_empty() { "this source" } else { src.trim() };
        let msg = if is_dup {
            format!("Duplicate schedule ID found for {label}. No payments were added from it.")
        } else {
            format!("Check the schedule for {label}. No payments were added from it.")
        };
        let action_btn = if is_dup {
            Button::new("Dismiss")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .on_press(|s: &mut App, _: &mut Tx| {
                    let dup_ids = s.data.duplicate_schedule_ids();
                    if let Some(n) = &mut s.cashflow.recorded_notice {
                        n.invalid.retain(|(id, _)| !dup_ids.contains(id));
                        if n.is_empty(&s.data) {
                            s.cashflow.recorded_notice = None;
                        }
                    }
                })
                .build(k)
                .key("cashflow/invalid-schedule/dismiss")
        } else {
            Button::new("Edit schedule\u{2026}")
                .variant(ButtonVariant::Neutral)
                .control_size(ControlSize::Small)
                .disabled(crate::ui::edits::locked())
                .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| {
                    s.route = Route::CashFlow;
                    s.set_cashflow_view(super::View::Schedules);
                    s.open_edit_schedule(sid, tx);
                }))
                .build(k)
                .key("cashflow/invalid-schedule/edit")
        };
        strips.push(
            row()
                .key("cashflow/invalid-schedule")
                .w_full()
                .max_w(width)
                .gap(10.0)
                .px(pad_x)
                .py(pad_y)
                .items_center()
                .flex_wrap()
                .radius(10.0)
                .fill(k.c.warning.bg)
                .border(1.0, k.c.warning.border)
                .role("alert")
                .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg).a11y_hidden())
                .child(text(msg).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(180.0))
                .child(action_btn),
        );
    }
    if strips.is_empty() {
        return None;
    }
    Some(
        col()
            .key("cashflow/recorded-strip")
            .w_full()
            .items_center()
            .px(theme::PAGE_PAD)
            .pt(if compact { 6.0 } else { 10.0 })
            .pb(2.0)
            .gap(8.0)
            .children(strips),
    )
}
