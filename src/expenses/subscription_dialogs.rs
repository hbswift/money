//! Subscriptions' dialogs (issue #36): Review with a suggestion's evidence, a subscription's
//! bills, Pause and Archive.

use rune::{El, ScrollSpec, Tx, col, row, text};
use rune_kit::{Kit, SegmentedControl};

use super::subscription_actions::{Dialog, LENGTHS, PauseForm};
use super::subscription_detail::change_words;
use super::summary::category_label;
use crate::app::App;
use crate::instant::PickNow;
use crate::model::book::plural;
use crate::model::reminders::every_choice;
use crate::model::subscription_report::{Charge, Entry, Kind, Report, Track, per_year};
use crate::model::subscriptions::{Pause, Phase, ReminderState, Stage};
use crate::model::{BillId, Date, Money};
use crate::ui::edits::OffWhenLocked;
use crate::ui::{ConfirmDialog, DateDraft, DateInput, FormDialog, MoneyText, badges, buttons, privacy, theme};

const ROW_H: f32 = 40.0;

/// `window_h`: how many bills a list shows before it scrolls goes by it.
pub(super) fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>, report: &Report, window_h: f32) {
    let rows = if window_h < 700.0 { 4 } else { 7 };
    match &s.expenses.subscriptions.dialog {
        None => {}
        Some(Dialog::Review(bill)) => {
            if let Some(t) = report.possible.iter().find(|t| t.last().is_some_and(|c| c.bill == *bill)) {
                review(s, k, layer, t, *bill, rows);
            }
        }
        Some(Dialog::Bills(id)) => {
            if let Some(e) = s.subscription_entry(*id) {
                bills(s, k, layer, &e, rows);
            }
        }
        Some(Dialog::Pause(f)) => {
            if let Some(e) = s.subscription_entry(f.id) {
                pause(s, k, layer, f, &e);
            }
        }
        Some(Dialog::Archive { id, ended }) => {
            if let Some(e) = s.subscription_entry(*id) {
                archive(s, k, layer, &e, ended);
            }
        }
    }
}

fn close(s: &mut App, _: &mut Tx) {
    s.expenses.subscriptions.dialog = None;
}

/// What a charge's row says beside its date.
fn charge_note(s: &App, charges: &[Charge], i: usize, phase: Option<(Phase, &[Pause])>) -> Option<String> {
    let c = &charges[i];
    if let Some((phase, pauses)) = phase {
        if let Phase::Archived { ended } = phase && c.date > ended {
            return Some("After it ended".into());
        }
        if pauses.iter().any(|p| p.from < c.date && c.date < p.until) {
            return Some("During a pause".into());
        }
    }
    if s.hide_amounts {
        return None;
    }
    let before = charges[..i].iter().rev().find(|b| b.kind == Kind::Regular);
    match (c.kind, before) {
        (Kind::Intro, _) => Some("Starting price".into()),
        (Kind::OneOff, _) => Some("This time only".into()),
        (Kind::Regular, Some(b)) if b.amount != c.amount => Some((c.amount - b.amount).format_signed(s.money_fmt())),
        _ => None,
    }
}

/// The original bills, newest first; each opens its form (with Space: Return is the dialog's).
fn bill_rows(s: &App, k: &Kit, t: &Track, phase: Option<(Phase, &[Pause])>, rows: usize) -> El {
    let lines: std::rc::Rc<Vec<(BillId, Date, Money, Option<String>)>> = std::rc::Rc::new(
        (0..t.charges.len()).rev().map(|i| (t.charges[i].bill, t.charges[i].date, t.charges[i].amount, charge_note(s, &t.charges, i, phase))).collect());
    let (keys, kit, n) = (lines.clone(), k.clone(), lines.len());
    let locked = s.read_only();
    let list = col().key("expenses/subscriptions/bills").w_full().growth(rune::GrowthSpec::default())
        .virtual_rows(n, ROW_H,
            move |_: &App, i| std::borrow::Cow::Owned(format!("expenses/subscriptions/bill-{}", keys[i].0)),
            move |s: &App, i| {
                let (id, date, amount, note) = &lines[i];
                let id = *id;
                let mut line = row().key(format!("expenses/subscriptions/bill-{id}")).w_full().h(ROW_H).px(8.0).gap(12.0).items_center()
                    .label(format!("{}{}", if locked { "" } else { "Edit bill on " }, date.short()))
                    .child(text(date.short()).font(theme::tabular(kit.ty.ui)).color(kit.c.text_base).single_line().w(96.0))
                    .child(text(note.clone().unwrap_or_default()).font(kit.ty.small).color(kit.c.text_muted).single_line().truncate().grow(1.0).w(0.0).min_w(0.0))
                    .child(MoneyText::new(*amount, s.money_fmt()).compact_if_huge().style(kit.ty.ui_medium).build(&kit));
                if !locked {
                    line = line.role("button").focusable(true).cursor(rune::Cursor::Pointer).hover_fill(kit.c.hover).press_fill(kit.c.pressed)
                        .on_press(move |s: &mut App, tx: &mut Tx| {
                            s.expenses.subscriptions.dialog = None;
                            s.open_edit_bill_focused(id, tx);
                        });
                    line = kit.focus_ring(line, 2.0, -2.0);
                }
                theme::row_rule(&kit, crate::ui::describe_row(line), i + 1 == n)
            });
    k.scroll_bar(col().key("expenses/subscriptions/bills-scroll").w_full().h(n.min(rows) as f32 * ROW_H).scroll(ScrollSpec::default()).child(list))
}

/// The payee's bills that aren't part of it.
fn others_words(t: &Track) -> Option<String> {
    (t.others > 0).then(|| format!("{} from {} {} part of it: extra payments, or at other times.", plural(t.others, "other bill"), t.payee, if t.others == 1 { "isn\u{2019}t" } else { "aren\u{2019}t" }))
}

fn review(s: &App, k: &Kit, layer: &mut Vec<El>, t: &Track, bill: BillId, rows: usize) {
    let (Some(first), Some(last), Some(price)) = (t.charges.first(), t.last(), t.price) else { return };
    let muted = |w: String| text(w).font(k.ty.ui).color(k.c.text_muted).wrap();
    let year = MoneyText::new(per_year(price, t.every), s.money_fmt()).compact_if_huge().shown();
    let head = row().w_full().gap(12.0).items_center().py(12.0).px(12.0).radius(k.radius.lg).fill(theme::tint(k))
        .child(badges::bill(k, &category_label(&s.data, t.category), &t.payee).disc(32.0))
        .child(col().grow(1.0).w(0.0).min_w(0.0)
            .child(text(t.payee.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().help_when_truncated(t.payee.clone()))
            .child(text(format!("{}  \u{b7}  {year} a year", every_choice(t.every))).font(k.ty.small).color(k.c.text_muted).single_line().truncate()))
        .child(MoneyText::new(price, s.money_fmt()).compact_if_huge().style(k.ty.ui_medium).build(k));
    let ids: Vec<BillId> = t.charges.iter().map(|c| c.bill).collect();
    let reminder = if s.data.reminder_like(&t.payee, t.every, &ids, None).is_some() { "Your reminder for it will be linked." } else { "You can add a reminder for it afterwards." };
    let mut dialog = FormDialog::new("expenses/subscriptions/review", "Is this a subscription?").width(470.0).open(true)
        .privacy(privacy::dialog_notice(s, k, "expenses/subscriptions/review"))
        .field(head)
        .field(muted(format!("{} from {} to {}.", plural(t.charges.len(), "bill"), first.date.short(), last.date.short())))
        .field(bill_rows(s, k, t, None, rows))
        .field(muted(change_words(s, t)));
    if let Some(words) = others_words(t) {
        dialog = dialog.field(muted(words));
    }
    dialog.field(muted(format!("Confirming adds it to your total. It changes no bill. {reminder}")))
        .footer_leading(buttons::secondary("Dismiss").on_press(move |s: &mut App, _: &mut Tx| s.settle_suggestion(bill, Stage::Dismissed)).build(k).key("expenses/subscriptions/review/dismiss"))
        .submit("Confirm", move |s: &mut App, _: &mut Tx| s.settle_suggestion(bill, Stage::Active))
        .on_cancel(close)
        .build(k, layer);
}

fn bills(s: &App, k: &Kit, layer: &mut Vec<El>, e: &Entry, rows: usize) {
    let t = &e.track;
    let pauses = s.data.subscription(e.id).map(|x| x.pauses.clone()).unwrap_or_default();
    let mut body = col().w_full().gap(12.0);
    if !t.charges.is_empty() {
        body = body.child(bill_rows(s, k, t, Some((e.phase, &pauses)), rows));
    }
    body = body.children(others_words(t).map(|w| text(w).font(k.ty.ui).color(k.c.text_muted).wrap()));
    let mut d = ConfirmDialog::new("expenses/subscriptions/view", format!("{} bills", t.payee), "").width(470.0).open(true).close_only().cancel_label("Done").on_cancel(close);
    if let Some(body) = privacy::confirm_body(s, k, "expenses/subscriptions/view", Some(body)) {
        d = d.body(body);
    }
    d.build(k, layer);
}

fn pause(s: &App, k: &Kit, layer: &mut Vec<El>, f: &PauseForm, e: &Entry) {
    fn date_of(s: &mut App) -> &mut DateDraft {
        match &mut s.expenses.subscriptions.dialog {
            Some(Dialog::Pause(f)) => &mut f.date,
            _ => &mut s.expenses.closed_date,
        }
    }
    let changing = matches!(e.phase, Phase::Paused(_));
    let name = &e.track.payee;
    let labels: Vec<String> = LENGTHS.iter().map(|n| plural(*n as usize, "month")).chain(["Pick a date".to_owned()]).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let choice = SegmentedControl::new(&labels, Some(f.length)).label("Pause for").off_when_locked()
        .width(Some(theme::segments_width(k, &labels)))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| if let Some(Dialog::Pause(f)) = &mut s.expenses.subscriptions.dialog { f.length = i; })
        .build(&theme::segments(k)).key("expenses/subscriptions/pause/length");
    let mut d = FormDialog::new("expenses/subscriptions/pause-form", if changing { format!("Change when {name} resumes") } else { format!("Pause {name}") })
        .width(470.0).open(true)
        .field(choice);
    if f.length == LENGTHS.len() {
        d = d.field(DateInput::new(&f.date).label("Resumes on").key("expenses/subscriptions/pause/date").build_with_submit(k, layer, date_of, App::submit_pause));
    }
    let line = |w: String, strong: bool| text(w).font(if strong { k.ty.ui_medium } else { k.ty.ui }).color(if strong { k.c.text_base } else { k.c.text_muted }).wrap();
    if let Some(until) = f.until(s.today) {
        d = d.field(line(format!("It resumes on {}.", until.short()), true).key("expenses/subscriptions/pause/until"));
    }
    let reminder = match e.reminder.and_then(|r| s.data.reminder(r)).map(|r| s.data.reminder_state(r, s.today)) {
        None => "",
        Some(ReminderState::Paused) => " Its reminder stays paused until you resume it.",
        Some(_) => " Its reminder pauses and resumes with it.",
    };
    d.field(line(format!("Until then nothing is due for it, and the charges left out come off its yearly cost.{reminder} Your bills stay as they are. Pause it with {name} too: Money doesn\u{2019}t contact anyone."), false))
        .submit(if changing { "Change date" } else { "Pause" }, |s: &mut App, _: &mut Tx| s.submit_pause())
        .on_cancel(close)
        .build(k, layer);
}

fn archive(s: &App, k: &Kit, layer: &mut Vec<El>, e: &Entry, ended: &DateDraft) {
    fn date_of(s: &mut App) -> &mut DateDraft {
        match &mut s.expenses.subscriptions.dialog {
            Some(Dialog::Archive { ended, .. }) => ended,
            _ => &mut s.expenses.closed_date,
        }
    }
    let changing = matches!(e.phase, Phase::Archived { .. });
    let name = &e.track.payee;
    let mut words = if changing { "Bills dated after this day are pointed out.".to_owned() } else {
        "It leaves your total and moves to Archived. Its price history and bills stay, and you can restore it.".to_owned()
    };
    if let Some(r) = e.reminder.and_then(|r| s.data.reminder(r)).filter(|_| !changing) {
        words.push_str(match s.data.reminder_state(r, s.today) {
            ReminderState::Paused => " Its reminder stays paused.",
            _ => " Its reminder stops too.",
        });
    }
    let help = e.track.last().filter(|_| !changing).map(|c| format!("Its last bill is dated {}.", c.date.short()));
    FormDialog::new("expenses/subscriptions/archive-form", if changing { format!("Change when {name} ended") } else { format!("Archive {name}?") })
        .width(440.0).open(true)
        .field(DateInput::new(ended).label("Ended on").key("expenses/subscriptions/archive/date").build_with_submit(k, layer, date_of, App::submit_archive))
        .field(text([help, Some(words)].into_iter().flatten().collect::<Vec<_>>().join(" ")).font(k.ty.ui).color(k.c.text_muted).wrap())
        .submit(if changing { "Change date" } else { "Archive" }, |s: &mut App, _: &mut Tx| s.submit_archive())
        .on_cancel(close)
        .build(k, layer);
}
