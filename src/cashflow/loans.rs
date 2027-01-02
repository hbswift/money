//! Cash flow's loan notes (67, 68, 70), Link a bill (71) and the months review (68).
//!
//! A known gap (a loan's month with no positive bill linked to it) withholds kept and the
//! savings rate; a loan nothing is linked to only qualifies the rate ("Logged bills only").
//! Either is answered by linking a bill already logged or logging one: nothing here adds
//! spending or records a payment by itself.

use rune::{El, Tx, col, el, row, text};
use rune_kit::{Kit, Select, SelectOption, TextInput};

use crate::app::App;
use crate::model::expenses::Period;
use crate::model::loans::Gap;
use crate::model::{AccountId, BillId, Date, payees};
use crate::ui::{FormDialog, badges, buttons, icons, theme};

/// Link a bill (71) while open.
#[derive(Clone, Debug, Default)]
pub struct LinkDialog {
    pub debt: AccountId,
    pub span: Option<Period>,
    /// Saved vs grew's interval (B4 point 8): its exact dates, and a bill of any sign (a
    /// refund corrects the payments). Cash flow's month takes payments only.
    pub exact: bool,
    pub search: rune::TextEdit,
    pub chosen: Option<BillId>,
    pub error: Option<String>,
}

fn month_name(d: Date) -> &'static str {
    d.month_long()
}

/// The two actions on a loan: Link a bill and Log bill
fn actions(k: &Kit, key: &str, debt: AccountId, month: Date, link_first: bool) -> El {
    let link = buttons::row_edit("Link a bill")
        .on_press(move |s: &mut App, _: &mut Tx| s.open_link_bill(debt, month))
        .build(k).key(format!("{key}/link"));
    let log = buttons::row_edit("Log bill")
        .on_press(move |s: &mut App, tx: &mut Tx| s.log_loan_bill(debt, month, tx))
        .build(k).key(format!("{key}/log"));
    if link_first { row().gap(4.0).child(link).child(log) } else { row().gap(4.0).child(log).child(link) }
}

/// One loan missing its payment in a month: the warning line and its actions.
pub fn gap_note(s: &App, k: &Kit, debt: AccountId, month: Date, inside: bool) -> El {
    let name = s.data.debt_label(debt);
    let words = format!("No bill linked to {name} in {}.", month_name(month));
    callout(k, true, &words, Some(actions(k, &format!("cashflow/gap-{debt}-{}", month.iso()), debt, month, true)), inside)
}

fn callout(k: &Kit, warning: bool, words: &str, trailing: Option<El>, compact: bool) -> El {
    let (banner, ink, glyph) = if warning {
        (crate::ui::Banner::Warning, k.c.warning.fg, &icons::WARNING)
    } else {
        (crate::ui::Banner::Info, k.c.icon_muted, &icons::INFO)
    };
    banner.row(k, compact).flex_wrap()
        .role(if warning { "alert" } else { "status" })
        .child(rune::icon(glyph, 16.0).color(ink))
        .child(text(words.to_owned()).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).w(0.0).min_w(160.0))
        .children(trailing)
}

/// The notes between the figures and the table: known gaps first, then loans with no link.
pub fn notes(s: &App, k: &Kit, gaps: &[Gap], unlinked: &[AccountId], compact: bool) -> Vec<El> {
    let mut out = Vec::new();
    let months: Vec<Date> = {
        let mut m: Vec<Date> = gaps.iter().map(|g| g.month).collect();
        m.sort_unstable_by(|a, b| b.cmp(a));
        m.dedup();
        m
    };
    match months.as_slice() {
        [] => {}
        [month] => {
            let here: Vec<&Gap> = gaps.iter().filter(|g| g.month == *month).collect();
            if let [g] = here.as_slice() {
                out.push(gap_note(s, k, g.debt, g.month, compact).key("cashflow/gap"));
            } else {
                let m = *month;
                let review = buttons::section_action(format!("Review {}", month_name(m)))
                    .on_press(move |s: &mut App, _: &mut Tx| s.cashflow.review = Some(m)).build(k).key("cashflow/review");
                out.push(callout(k, true, &format!("No bill linked to {} loans in {}. Check the month before using the rate.", here.len(), month_name(m)), Some(review), compact).key("cashflow/gap"));
            }
        }
        many => {
            let newest = many[0];
            let review = buttons::section_action("Review months")
                .on_press(move |s: &mut App, _: &mut Tx| s.cashflow.review = Some(newest)).build(k).key("cashflow/review");
            out.push(callout(k, true, &format!("Check bills for {} months before using the rate.", many.len()), Some(review), compact).key("cashflow/gap"));
        }
    }
    match unlinked {
        [] => {}
        [debt] => {
            let name = s.data.debt_label(*debt);
            // The latest elapsed month of the dates chosen.
            let month = s.cashflow_span().to.first_of_month();
            out.push(callout(k, false, &format!("No bills are linked to {name}. The rate counts all logged bills."), Some(actions(k, "cashflow/unlinked", *debt, month, false)), compact).key("cashflow/unlinked"));
        }
        many => {
            // It only looks (its own actions are off in a book that can't be changed).
            let review = buttons::section_action("Review loans")
                .on_press(|s: &mut App, _: &mut Tx| s.cashflow.review_loans = true).build(k).key("cashflow/review-loans");
            out.push(callout(k, false, &format!("{} loans have no linked bills. The rate counts all logged bills.", many.len()), Some(review), compact).key("cashflow/unlinked"));
        }
    }
    out
}

impl App {
    /// After an edit made from a review (a bill linked or logged): a review with nothing left
    /// in it goes; one with rows left stays, under the next edit.
    pub fn settle_loan_reviews(&mut self) {
        // The review lists every month still missing a payment (its Select): the month just
        // settled gives way to the newest one left, and the review closes with the last.
        if let Some(m) = self.cashflow.review {
            let gaps = self.data.loan_gaps(self.cashflow_span(), self.today);
            if !gaps.iter().any(|g| g.month == m) {
                self.cashflow.review = gaps.iter().map(|g| g.month).max();
            }
        }
        if self.cashflow.review_loans && self.data.unlinked_loans(self.today).is_empty() {
            self.cashflow.review_loans = false;
        }
    }

    /// Link a bill for `debt` in the month starting `month` (cut to today). A review it was
    /// opened from stays behind it.
    pub fn open_link_bill(&mut self, debt: AccountId, month: Date) {
        let span = Period { from: month.first_of_month(), to: month.last_of_month().min(self.today) };
        self.cashflow.link = Some(LinkDialog { debt, span: Some(span), ..LinkDialog::default() });
    }

    /// Link a bill for `debt` over Saved vs grew's pair: its included dates, `from` up to the
    /// day before `to` (B4, point 8).
    pub fn open_link_bill_span(&mut self, debt: AccountId, from: Date, to: Date) {
        self.cashflow.review = None;
        self.cashflow.link = Some(LinkDialog { debt, span: Some(Period { from, to: to.add_days(-1) }), exact: true, ..LinkDialog::default() });
    }

    /// Log bill for `debt`: the reminder's prefilled form when one is due in that month,
    /// else the ordinary bill form with the debt chosen and the month's latest elapsed day.
    pub fn log_loan_bill(&mut self, debt: AccountId, month: Date, tx: &mut Tx) {
        // That month's own unanswered occurrence, whatever earlier one is still open.
        let month = month.first_of_month();
        let due = self.data.reminders.iter().filter(|r| r.debt == Some(debt) && !r.paused)
            .find_map(|r| {
                let mut i = 0u32;
                loop {
                    let d = r.date_of(i);
                    if d.first_of_month() > month || d > self.today || i > 10_000 {
                        return None;
                    }
                    if d.first_of_month() == month && r.resolution(i).is_none() && !self.data.reminder_skips(r, d) {
                        return Some((r.id, i));
                    }
                    i += 1;
                }
            });
        if let Some((id, i)) = due {
            self.log_reminder_bill(id, i, tx);
            return;
        }
        let day = month.last_of_month().min(self.today);
        let mut f = crate::expenses::BillForm::new(day, None);
        f.debt = Some(debt);
        self.expenses.form = Some(f);
        tx.focus_when_shown(crate::expenses::FIRST_FIELD, true);
    }

    /// Link bill: the debt set on the chosen bill (and, when exactly one unanswered reminder
    /// occurrence of that loan falls in the bill's month, that occurrence answered by it).
    pub fn link_bill(&mut self) {
        let Some(l) = self.cashflow.link.clone() else { return };
        let Some(id) = l.chosen else { return };
        let ok = self.data.bill(id).is_some_and(|b| b.debt.is_none() && (b.amount.is_positive() || (l.exact && !b.amount.is_zero())) && l.span.is_none_or(|p| p.contains(b.date)));
        if !ok {
            if let Some(d) = &mut self.cashflow.link { d.error = Some("That bill is no longer available. Choose another bill.".into()); }
            return;
        }
        // The one reminder occurrence this payment answers, said in the dialog (B3 point 8).
        let occurrence = self.data.reminder_linked_by(id, l.debt);
        let mut trial = self.data.clone();
        if let Some(b) = trial.bills.iter_mut().find(|b| b.id == id) {
            b.debt = Some(l.debt);
        }
        let Some(links) = self.links_settled(crate::networth::link_question::Then::LinkBill, &trial) else { return };
        self.clear_replaced_drafts(&links);
        self.edit(|d| {
            if let Some(b) = d.bills.iter_mut().find(|b| b.id == id) {
                b.debt = Some(l.debt);
            }
            if let Some((rid, i, _)) = occurrence {
                d.resolve_reminder(rid, i, Some(id));
            }
            d.resolve_link_changes(&links);
        });
        self.cashflow.link = None;
        self.settle_loan_reviews();
        self.prune_change_state();
    }
}

/// Whether an edit started from a review or a month's detail is on screen: the parent waits
/// behind it, unmounted, and comes back on the same month when it finishes or is cancelled.
pub(super) fn editing_from_review(s: &App) -> bool {
    s.cashflow.link.is_some() || s.expenses.form.is_some() || s.expenses.matching.is_some()
        || s.networth.link_question.is_some() || s.cashflow.form.is_some()
}

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    link_dialog(s, k, layer);
    if !editing_from_review(s) {
        review_dialog(s, k, layer);
        review_loans_dialog(s, k, layer);
    }
}

/// Loans without linked bills (B2, "No link to a loan at all"): 68's list, the neutral line
/// in place of the warning, each loan's Link a bill and Log bill for the latest elapsed
/// month of the dates chosen.
fn review_loans_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if !s.cashflow.review_loans {
        return;
    }
    let loans = s.data.unlinked_loans(s.today);
    let month = s.cashflow_span().to.first_of_month();
    let mut table = col().key("cashflow/review-loans/list").w_full().role("table").label("Loans without linked bills")
        .child(row().w_full().h(29.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(text("No bills linked").font(k.ty.small).color(k.c.text_muted)));
    for debt in &loans {
        let a = s.data.account(*debt);
        let mark = a.map(|a| badges::account(k, a.category, &a.name).disc(24.0)).unwrap_or_else(el);
        table = table.child(row().w_full().h(50.0).gap(8.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(mark)
            .child(text(s.data.debt_label(*debt)).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).w(0.0).single_line().truncate())
            .child(actions(k, &format!("cashflow/review-loans/{debt}"), *debt, month, true)));
    }
    FormDialog::new("cashflow/review-loans", "Loans without linked bills").in_book(s, k).width(484.0).open(true).only_looks()
        .field(callout(k, false, &if loans.len() == 1 { "1 loan has no linked bills. The rate counts all logged bills.".to_owned() } else { format!("{} loans have no linked bills. The rate counts all logged bills.", loans.len()) }, None, false))
        .field(table)
        .field(text("If you already logged a payment, link its bill. Linking a bill keeps the amount you spent unchanged.").font(k.ty.small).color(k.c.text_muted).wrap())
        .submit("Done", |s: &mut App, _: &mut Tx| s.cashflow.review_loans = false)
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.review_loans = false)
        .build(k, layer);
}

/// A bill on Link a bill's list, chosen or not.
fn bill_row(s: &App, k: &Kit, id: BillId, on: bool) -> El {
    let Some(b) = s.data.bill(id) else { return el() };
    let badge_cat = crate::expenses::category_name(&s.data, b.category);
    let cat = crate::expenses::bill_category_summary(&s.data, b);
    // Inside the list's scroll: the ring is drawn within the card.
    let card = row().key(format!("cashflow/link/bill-{id}")).w_full().gap(8.0).items_center().py(12.0).px(12.0).radius(12.0)
        .fill(if on { theme::selected(k) } else { theme::tint(k) })
        .role("radio").a11y_selected(on).focusable(true).cursor(rune::Cursor::Pointer)
        .label(format!("{}, {}, {}, {}", b.payee, cat, b.date.short(), b.amount.format(s.money_fmt())))
        .on_press(move |s: &mut App, _: &mut Tx| if let Some(l) = &mut s.cashflow.link { l.chosen = Some(id); l.error = None; })
        .child(badges::bill(k, &badge_cat, &b.payee).disc(32.0))
        .child(col().grow(1.0).w(0.0).min_w(0.0)
            .child(text(b.payee.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
            .child(text(format!("{cat}  \u{b7}  {}", b.date.short())).font(k.ty.small).color(k.c.text_muted).single_line().truncate()))
        .child(text(b.amount.format(s.money_fmt())).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base));
    let card = if on { card } else { card.hover_fill(k.c.hover).press_fill(k.c.pressed) };
    k.focus_ring(card, 2.0, -2.0)
}

fn link_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(l) = &s.cashflow.link else { return };
    let name = s.data.debt_label(l.debt);
    let query = payees::key(&l.search.text);
    let span = l.span.unwrap_or(Period { from: s.today.first_of_month(), to: s.today });
    let pool: Vec<&crate::model::Bill> = s.data.linkable_bills(span, l.exact).into_iter().filter(|b| query.is_empty() || payees::key(&b.payee).contains(&query)).collect();
    // What is chosen counts only while the search still shows it.
    let chosen = l.chosen.filter(|id| pool.iter().any(|b| b.id == *id)).or_else(|| (pool.len() == 1 && !query.is_empty()).then(|| pool[0].id));
    let search = TextInput::new(&l.search).label("Find a payee").placeholder("Find a payee").leading_icon(&icons::SEARCH).leading_icon_size(16.0).width(None)
        .on_edit(|s: &mut App| &mut s.cashflow.link.get_or_insert_with(LinkDialog::default).search)
        .build(k).key("cashflow/link/search");
    let mut d = FormDialog::new("cashflow/link", format!("Link a bill to {name}")).in_book(s, k).width(470.0).open(true)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "cashflow/link"))
        .description(if l.exact {
            format!("Choose a bill you already logged from {}.", crate::networth::link_question::span_words_of(span))
        } else {
            format!("Choose a bill you already logged in {} {}.", span.from.month_long(), span.from.year())
        })
        .field(search);
    if pool.is_empty() {
        let (debt, month) = (l.debt, span.from);
        d = d.field(col().w_full().gap(4.0).items_center().py(16.0)
            .child(text("No matching bills").font(k.ty.ui_medium).color(k.c.text_base))
            .child(text("Try another payee or log the bill yourself.").font(k.ty.small).color(k.c.text_muted))
            .child(buttons::row_edit("Log bill").on_press(move |s: &mut App, tx: &mut Tx| { s.cashflow.link = None; s.log_loan_bill(debt, month, tx); }).build(k).key("cashflow/link/log")));
    } else {
        // Every candidate, built only while in view.
        let ids: std::rc::Rc<Vec<BillId>> = std::rc::Rc::new(pool.iter().map(|b| b.id).collect());
        let (keys, kit) = (ids.clone(), k.clone());
        let list = col().key("cashflow/link/bills").w_full().gap(8.0).role("radiogroup").label("Bills").growth(rune::GrowthSpec::default())
            .virtual_rows(ids.len(), 58.0,
                move |_: &App, i| keys.get(i).map_or_else(|| format!("cashflow/link/row-{i}"), |id| format!("cashflow/link/bill-{id}")).into(),
                move |s: &App, i| ids.get(i).map_or_else(el, |id| bill_row(s, &kit, *id, chosen == Some(*id))));
        d = d.field(rune::el().w_full().h((pool.len().min(5) as f32) * 66.0).scroll(rune::ScrollSpec::default()).child(list));
    }
    if let Some((rid, _, due)) = chosen.and_then(|id| s.data.reminder_linked_by(id, l.debt))
        && let Some(r) = s.data.reminder(rid)
    {
        d = d.field(text(format!("This also clears the {} reminder for {}.", due.short(), r.payee)).font(k.ty.ui).color(k.c.text_muted).wrap().key("cashflow/link/clears"));
    }
    if let Some(e) = &l.error {
        d = d.field(text(e.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert"));
    }
    d.field(text("The bill already counts in spending. Saved vs grew will use it when you compare snapshots that cover this date.").font(k.ty.small).color(k.c.text_muted).wrap())
        .submit_enabled(chosen.is_some())
        .submit("Link bill", move |s: &mut App, _: &mut Tx| {
            if let Some(l) = &mut s.cashflow.link { l.chosen = chosen; }
            s.link_bill();
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.link = None)
        .build(k, layer);
}

/// Review a month's missing loans (68).
fn review_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(month) = s.cashflow.review else { return };
    let span = s.cashflow_span();
    let all = s.data.loan_gaps(span, s.today);
    let here: Vec<&Gap> = all.iter().filter(|g| g.month == month).collect();
    let p = Period { from: month.max(span.from), to: month.last_of_month().min(span.to) };
    let f = s.data.flow(p);
    let mut d = FormDialog::new("cashflow/review", format!("{} {}", month.month_long(), month.year())).in_book(s, k).width(484.0).open(true).only_looks()
        .privacy(crate::ui::privacy::dialog_notice(s, k, "cashflow/review"))
        .description(format!("{}  \u{b7}  {} spent through {}", crate::model::book::plural(f.bills, "bill"), f.spent.format(s.money_fmt()), p.to.short()));
    let mut months: Vec<Date> = all.iter().map(|g| g.month).collect();
    months.sort_unstable_by(|a, b| b.cmp(a));
    months.dedup();
    if months.len() > 1 {
        let options: Vec<SelectOption> = months.iter().map(|m| SelectOption::new(m.iso(), format!("{} {}", m.month_long(), m.year()))).collect();
        let current = month.iso();
        d = d.field(Select::options("cashflow/review/month", &options).label("Month to review").current(Some(&current))
            .open_state(&s.cashflow.review_menu, |s: &mut App| &mut s.cashflow.review_menu)
            .on_choose(|s: &mut App, id: &str, _: &mut Tx| s.cashflow.review = Date::parse_iso(id))
            .build(k, layer));
    }
    d = d.field(callout(k, true, "Kept and the savings rate are incomplete. Check these loans before using the rate.", None, false));
    let mut table = col().key("cashflow/review/loans").w_full().role("table").label("No bill linked")
        .child(row().w_full().h(29.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(text("No bill linked").font(k.ty.small).color(k.c.text_muted)));
    for g in &here {
        let a = s.data.account(g.debt);
        let name = s.data.debt_label(g.debt);
        let mark = a.map(|a| badges::account(k, a.category, &a.name).disc(24.0)).unwrap_or_else(el);
        table = table.child(row().w_full().h(50.0).gap(8.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(mark)
            .child(text(name).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).w(0.0).single_line().truncate())
            .child(actions(k, &format!("cashflow/review/{}", g.debt), g.debt, g.month, true)));
    }
    d.field(table)
        .field(text("If you already logged a payment, link its bill. Linking a bill keeps the amount you spent unchanged.").font(k.ty.small).color(k.c.text_muted).wrap())
        .submit("Done", |s: &mut App, _: &mut Tx| s.cashflow.review = None)
        .on_cancel(|s: &mut App, _: &mut Tx| s.cashflow.review = None)
        .build(k, layer);
}
