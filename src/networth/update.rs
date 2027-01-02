//! "Update balances": one amount per account, a date and a note; saving records a snapshot.
//! Also edits an existing snapshot (same form, opened from History).
//!
//! Built for doing monthly: the first amount has focus as it opens, each amount selects itself
//! when Tab reaches it (type to replace), Tab walks down the list, Enter saves. The list scrolls
//! inside the dialog; the buttons stay put. When accounts name places, the lines sit under the
//! same place headings as the accounts table, each with the sum of what is typed under it.

use rune::{Align, El, Tx, col, icon, row, text};
use rune_kit::{Kit, TextInput};

use crate::app::App;
use crate::model::places::group_by_place;
use crate::model::prices::By;
use crate::model::{AccountId, AccountKind, Data, Date, Money, Snapshot, SnapshotId, Totals};
use crate::ui::theme::{self, tabular};
use crate::ui::{AmountDraft, AmountField, DateDraft, DateInput, FormDialog, MoneyText, TextDraft, badges, icons};

/// One account's line in the form.
#[derive(Clone, Debug)]
pub struct BalanceLine {
    pub account: AccountId,
    pub amount: AmountDraft,
    offered: String,
    origin: By,
}

/// Even retyping the same digits counts as a hand entry. Rune reports an empty field as
/// non-pristine even before the first edit, so check the history for an intentional blank.
fn untouched(edit: &rune::TextEdit, offered: &str) -> bool {
    edit.text == offered && (edit.is_pristine() || (edit.text.is_empty() && edit.history_len() == (0, 0)))
}

impl BalanceLine {
    fn new(account: AccountId, value: Option<Money>, origin: By) -> Self {
        let amount = AmountDraft::grouped(value);
        Self { account, offered: amount.edit.text.clone(), amount, origin }
    }

    pub(super) fn by(&self) -> By {
        if untouched(&self.amount.edit, &self.offered) { self.origin } else { By::Typed }
    }
}

/// The form's state while the dialog is open.
#[derive(Clone, Debug, Default)]
pub struct UpdateBalances {
    /// The snapshot being edited; `None` records a new one.
    pub editing: Option<SnapshotId>,
    /// Where the untouched fields came from. Only Edit snapshot moves this snapshot.
    source: Option<SnapshotId>,
    pub date: DateDraft,
    pub note: TextDraft,
    pub lines: Vec<BalanceLine>,
    /// A problem with the form as a whole.
    pub error: Option<String>,
    /// Saving would break this many amounts between snapshots (Saved vs grew): asked first,
    /// about exactly this change.
    pub breaking: Option<(usize, Proposal)>,
    /// The change the owner said Continue to. It approves that change only: a different date
    /// or different balances ask again, and it goes when any later question is cancelled.
    pub break_ok: Option<Proposal>,
    /// Opened from this goal's page: saved or cancelled, the owner is taken back to it.
    pub back_to: Option<crate::model::GoalId>,
    /// Opened from Balance dates' "Review N balances" button (used to keep keyboard focus
    /// sensible when saving clears the review button).
    pub from_review: bool,
    /// Accounts selected for focused review (from Balance dates). All accounts stay in `lines`
    /// so saving never omits hidden accounts; `review_only` only narrows what is displayed
    /// while on `review_date` (edited lines always stay visible).
    pub review_ids: Vec<AccountId>,
    pub review_label: &'static str,
    pub review_date: Option<Date>,
    pub review_only: bool,
    /// For a day gone by: no amount is offered on a date without a snapshot.
    past: bool,
}

/// A snapshot as Update balances would save it: its date and every balance in it.
pub type Proposal = (Date, Vec<(AccountId, Money)>);

impl UpdateBalances {
    /// Compare with the most recent record at or before the chosen date.
    /// When moving a snapshot, its old position will no longer exist.
    fn baseline<'a>(&self, data: &'a crate::model::Data) -> Option<&'a Snapshot> {
        let on = self.date.date()?;
        data.snapshots.iter().rev().find(|snap| snap.date == on || (snap.date < on && Some(snap.id) != self.editing))
    }

    /// Empty cells are omitted on save. One incomplete or invalid entry
    /// suppresses the estimate instead of quietly using a partial total.
    fn preview(&self, data: &crate::model::Data) -> Option<Totals> {
        self.date.date()?;
        let cells: Vec<_> = self.lines.iter().filter(|l| !l.amount.edit.text.trim().is_empty())
            .map(|l| l.amount.parse(data.symbol(), true).map(|m| (l.account, m)))
            .collect::<Result<_, _>>().ok()?;
        (!cells.is_empty()).then(|| Totals::from_balances(&data.accounts, cells))
    }

    /// Update balances starts from today's record, if there is one. Edit snapshot always
    /// starts from the chosen record, even when it will be moved onto another date.
    pub fn new(data: &Data, editing: Option<SnapshotId>, today: Date) -> UpdateBalances {
        let edited = editing.and_then(|id| data.snapshot(id));
        let snap = edited.or_else(|| data.snapshot_on(today));
        Self {
            editing: edited.map(|s| s.id),
            source: snap.map(|s| s.id),
            date: DateDraft::new(snap.map_or(today, |s| s.date)),
            note: TextDraft::new(snap.map_or("", |s| s.note.as_str())),
            lines: Self::rows(data, snap, false),
            ..Self::default()
        }
    }

    /// A new snapshot for a day gone by, with nothing filled in.
    pub fn past(data: &Data, on: Date) -> UpdateBalances {
        Self { date: DateDraft::new(on), lines: Self::rows(data, None, true), past: true, ..Self::default() }
    }

    /// Update balances opened from Balance dates' "Review N balances" button, focused on
    /// `review_ids` while keeping every account in the form so saving preserves the rest.
    pub fn review(data: &Data, today: Date, review_ids: Vec<AccountId>, review_label: &'static str) -> UpdateBalances {
        let mut form = Self::new(data, None, today);
        form.from_review = true;
        let kept: Vec<AccountId> = review_ids.into_iter().filter(|id| form.lines.iter().any(|l| l.account == *id)).collect();
        if data.latest_snapshot().is_none_or(|s| today >= s.date) && !kept.is_empty() {
            form.review_only = kept.len() < form.lines.len();
            form.review_ids = kept;
            form.review_label = review_label;
            form.review_date = form.date.date();
        }
        form
    }

    /// Expands an open review form if the calendar day rolled past the date it was built for.
    pub(crate) fn on_date_roll(&mut self, today: Date) {
        if self.review_date.is_some_and(|d| d != today) {
            (self.review_only, self.review_date) = (false, None);
            self.review_ids.clear();
        }
    }

    /// Whether the form is still on the date its review filter applies to.
    fn review_active(&self) -> bool { self.review_date.is_some() && self.date.date() == self.review_date }

    fn active_review_count(&self) -> usize { self.lines.iter().filter(|l| self.review_ids.contains(&l.account)).count() }

    /// Whether `l` is displayed in the form (edited lines always stay visible so a filtered
    /// save can never apply hidden edits or omissions).
    pub(super) fn is_line_shown(&self, l: &BalanceLine) -> bool {
        !self.review_only || !self.review_active() || self.review_ids.contains(&l.account) || !untouched(&l.amount.edit, &l.offered)
    }

    fn rows(data: &Data, snap: Option<&Snapshot>, past: bool) -> Vec<BalanceLine> {
        data.balance_form(snap.map(|s| s.id)).into_iter().map(|(id, amount)| {
            BalanceLine::new(id, amount.filter(|_| snap.is_some() || !past), snap.and_then(|s| s.by(id)).unwrap_or(By::Kept))
        }).collect()
    }

    /// Follow the date only in Update balances. Refresh the defaults, including omissions and
    /// archived balances, but never replace a hand edit, even one to an archived account.
    pub(super) fn follow_date(&mut self, data: &Data) {
        let Some(date) = self.date.date() else { return };
        if self.review_date.is_some() && Some(date) != self.review_date {
            self.review_only = false;
        }
        let snap = data.snapshot_on(date);
        let source = snap.map(|s| s.id);
        if self.editing.is_some() || self.source == source {
            return;
        }
        let old = self.source.and_then(|id| data.snapshot(id));
        if untouched(&self.note.edit, old.map_or("", |s| s.note.as_str())) {
            self.note = TextDraft::new(snap.map_or("", |s| s.note.as_str()));
        }
        let mut rows = Self::rows(data, snap, self.past);
        for line in self.lines.drain(..).filter(|l| !untouched(&l.amount.edit, &l.offered)) {
            if let Some(row) = rows.iter_mut().find(|r| r.account == line.account) {
                *row = line;
            } else {
                rows.push(line);
            }
        }
        self.lines = rows;
        self.source = source;
        let active_review = self.active_review_count();
        if active_review == 0 || active_review >= self.lines.len() {
            self.review_only = false;
        }
    }

    /// The first invalid field in visual order: `(row key, field key)`.
    pub(super) fn first_invalid(&self, data: &Data) -> Option<(String, String)> {
        if self.date.error.is_some() {
            return Some(("networth/update/top".into(), "networth/update/date-month".into()));
        }
        let filtered = self.review_only && self.review_active();
        for kind in [AccountKind::Asset, AccountKind::Liability] {
            let lines: Vec<&BalanceLine> = self
                .lines
                .iter()
                .filter(|l| self.is_line_shown(l) && data.account(l.account).is_some_and(|a| a.kind() == kind))
                .collect();
            if !data.uses_places() || filtered {
                if let Some(bad) = lines.into_iter().find(|l| l.amount.error.is_some()) {
                    return Some((format!("networth/update/line-{}", bad.account), format!("networth/update/amount-{}", bad.account)));
                }
                continue;
            }
            for g in group_by_place(lines.iter().filter_map(|l| data.account(l.account))) {
                if let Some(bad) = lines.iter().find(|l| g.accounts.iter().any(|a| a.id == l.account) && l.amount.error.is_some()) {
                    return Some((format!("networth/update/line-{}", bad.account), format!("networth/update/amount-{}", bad.account)));
                }
            }
        }
        None
    }
}

fn form(s: &mut App) -> &mut UpdateBalances {
    s.networth.update.get_or_insert_with(UpdateBalances::default)
}

/// The draft for `account`'s line (a throwaway one if a late event finds the form gone).
fn line(s: &mut App, account: AccountId) -> &mut AmountDraft {
    let f = form(s);
    let i = match f.lines.iter().position(|l| l.account == account) {
        Some(i) => i,
        None => {
            f.lines.push(BalanceLine::new(account, None, By::Kept));
            f.lines.len() - 1
        }
    };
    &mut f.lines[i].amount
}

/// Mounts the dialog in `layer` while it's open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.networth.update else { return };
    if let Some((n, _)) = &f.breaking {
        let n = *n;
        let words = if n == 1 { "This change will remove 1 amount between snapshots. Enter it again for the new dates.".to_owned() } else { format!("This change will remove {n} amounts between snapshots. Enter them again for the new dates.") };
        crate::ui::ConfirmDialog::new("networth/update/break", "Change these snapshots?", words).width(440.0).open(true).cancel_is_default()
            .confirm("Continue", crate::instant::switching(|s: &mut App, tx: &mut Tx| {
                if let Some(f) = &mut s.networth.update { f.break_ok = f.breaking.take().map(|(_, p)| p); }
                s.submit_update_balances_tx(tx);
            }))
            .on_cancel(|s: &mut App, _: &mut Tx| if let Some(f) = &mut s.networth.update { f.breaking = None; })
            .build(k, layer);
        return;
    }
    let d = &s.data;
    let sym = s.money_fmt();
    let before = f.baseline(d);
    let date = DateInput::new(&f.date).label("Date").inline(true).key("networth/update/date")
        .build_with_change(k, layer, |s: &mut App| &mut form(s).date, |s| {
            if let Some(f) = &mut s.networth.update { f.follow_date(&s.data); }
        });
    let note = TextInput::new(&f.note.edit).disabled(crate::ui::edits::locked()).label("Note").placeholder("Add a note to this snapshot").height(32.0)
        .width(None).on_edit(|s: &mut App| &mut form(s).note.edit).build(k).key("networth/update/note");
    let top = row().key("networth/update/top").w_full().gap(12.0).items_start().child(date)
        .child(col().w(0.0).grow(1.0).min_w(0.0).child(note));
    let replaced = f.date.date().and_then(|on| d.snapshot_replaced(f.editing, on));
    let ref_date = f.date.date().unwrap_or(s.today);
    let stamp = before.map(|b| if f.date.date().is_some_and(|d| d.year() == b.date.year()) {
        format!("{} {}", b.date.month_short(), b.date.day())
    } else { b.date.short() }).unwrap_or_else(|| "Previous".to_owned());
    let heading = |label: &str| text(label.to_owned()).font(k.ty.small_medium).color(k.c.text_muted).align(Align::End).single_line();
    let headers = row().w_full().gap(GAP).px(PAD).h(32.0).items_center()
        .child(heading("Account").align(Align::Start).grow(1.0))
        .child(heading("Balance as of").align(Align::Start).w(AS_OF_WIDTH))
        .child(heading(&stamp).w(PREV_WIDTH))
        .child(heading("New balance").w(FIELD).pr(8.0))
        .child(heading("Change").w(CHANGE_WIDTH));
    let mut list = col().key("networth/update/lines").w_full()
        .fill(theme::card_fill(k)).radius(k.radius.lg).border(1.0, k.c.border_weak).pb(8.0).child(headers);
    let first_error = f.first_invalid(d);
    let mut first = true;
    let filtered = f.review_only && f.review_active();
    for kind in [AccountKind::Asset, AccountKind::Liability] {
        let lines: Vec<&BalanceLine> = f
            .lines
            .iter()
            .filter(|l| f.is_line_shown(l) && d.account(l.account).is_some_and(|a| a.kind() == kind))
            .collect();
        if lines.is_empty() {
            continue;
        }
        let debt = kind == AccountKind::Liability;
        let title = if debt { "Liabilities" } else { "Assets" };
        let mut group = row().w_full().h(24.0).px(PAD).gap(8.0).fill(theme::group(k)).items_center()
            .child(text(title).font(k.ty.small_medium).color(k.c.text_base));
        if debt {
            group = group.child(text("Amounts owed").font(k.ty.small).color(k.c.text_muted));
        }
        list = list.child(group);
        if !d.uses_places() || filtered {
            for l in lines {
                list = list.child(line_row(s, k, f, ref_date, before, l, first && first_error.is_none()));
                first = false;
            }
            continue;
        }
        // The table's groups and order: a heading per place with the sum of what is typed
        // under it. Tab still walks straight down the amounts.
        for g in group_by_place(lines.iter().filter_map(|l| d.account(l.account))) {
            let of_group = |l: &&&BalanceLine| g.accounts.iter().any(|a| a.id == l.account);
            let typed: Money = lines.iter().filter(of_group).filter_map(|l| l.amount.parse(sym.currency_symbol(), true).ok()).sum();
            let half = if kind == AccountKind::Asset { "assets" } else { "liabilities" };
            list = list.child(
                row()
                    .key(format!("networth/update/place-{half}-{}", g.key()))
                    .w_full()
                    .gap(12.0)
                    .pt(8.0).pl(PAD).pr(PAD + CHANGE_WIDTH + GAP)
                    .pb(4.0)
                    .items_center()
                    .label(format!("{}, {}", g.title(), if kind == AccountKind::Liability { crate::ui::owed_words(typed, sym) } else { typed.format(sym) }))
                    .child(text(g.title().to_owned()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).shrink().min_w(0.0).single_line().truncate())
                    .child({
                        let total = MoneyText::new(typed, sym).muted().style(tabular(k.ty.ui));
                        // A place whose debts are in credit reads as a credit, not a loss.
                        if kind == AccountKind::Liability { total.owed() } else { total }.build(k).w(FIELD).pr(8.0)
                    }),
            );
            for l in lines.iter().filter(of_group) {
                list = list.child(line_row(s, k, f, ref_date, before, l, first && first_error.is_none()));
                first = false;
            }
        }
    }
    if first {
        list = list.child(text("No active accounts. Add an account first.").font(k.ty.ui).color(k.c.text_muted));
    }
    if let Some((row, field)) = first_error {
        list = list.on_mount(move |_: &mut App, tx: &mut Tx| {
            crate::ui::reveal_invalid_in_dialog(tx, "networth/update", None, row.clone(), field.clone());
        });
    }

    let title = if f.editing.is_some() { "Edit snapshot" } else { "Update balances" };
    let submit = if replaced.is_some() { "Replace snapshot" } else { "Save snapshot" };
    let mut dialog = FormDialog::new("networth/update", title).open(true).in_book(s, k)
        .privacy(crate::ui::privacy::dialog_notice(s, k, "networth/update"))
        .width(780.0).field(top).preview(preview(s, k, f, before));
    if let Some(r) = replaced {
        dialog = dialog.field(replace_warning(k, r.date));
    } else if f.past {
        dialog = dialog.description("Enter what each account held that day. Leave out any you don\u{2019}t know.");
    }
    let active_review = f.active_review_count();
    if f.review_active() && active_review > 0 {
        let has_prefilled = f.lines.iter().any(|l| f.review_ids.contains(&l.account) && !l.offered.is_empty());
        if active_review < f.lines.len() {
            let extra_edited = f.lines.iter().filter(|l| !f.review_ids.contains(&l.account) && !untouched(&l.amount.edit, &l.offered)).count();
            let bar = super::freshness_copy::ReviewBar {
                review_only: f.review_only, review_label: f.review_label, review: active_review,
                extra_edited, total: f.lines.len(), replacing_source: f.source.is_some(), has_prefilled,
            };
            dialog = dialog.field(super::freshness_copy::review_bar(k, bar));
        } else if has_prefilled {
            dialog = dialog.field(super::freshness_copy::review_retype_bar(k));
        }
    }
    dialog
        .field(list)
        .error(f.error.clone())
        .danger_submit(replaced.is_some())
        .submit(submit, crate::instant::switching(|s: &mut App, tx: &mut Tx| { s.submit_update_balances_tx(tx); }))
        .on_cancel(crate::instant::switching(|s: &mut App, _: &mut Tx| s.close_update_balances()))
        .build(k, layer);
}

/// "Saving replaces the snapshot already on this date", shown before the user saves.
fn replace_warning(k: &Kit, on: Date) -> El {
    let words = format!("There's already a snapshot on {}. Saving replaces its balances and note.", on.short());
    crate::ui::Banner::Warning.row(k, true).key("networth/update/replaces")
        .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
        .child(text(words).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).shrink().min_w(0.0))
}

const AS_OF_WIDTH: f32 = 152.0;
const PREV_WIDTH: f32 = 104.0;
const FIELD: f32 = 128.0;
const CHANGE_WIDTH: f32 = 96.0;
const GAP: f32 = 12.0;
const PAD: f32 = 12.0;

fn line_row(
    s: &App,
    k: &Kit,
    f: &UpdateBalances,
    ref_date: Date,
    before: Option<&Snapshot>,
    l: &BalanceLine,
    first: bool,
) -> El {
    let Some(a) = s.data.account(l.account) else { return col() };
    let id = a.id;
    let sym = s.money_fmt();
    let old = before.and_then(|snap| snap.balance(id));
    let blank = l.amount.edit.text.trim().is_empty();
    let edited = !untouched(&l.amount.edit, &l.offered);
    let value = (!blank).then(|| l.amount.parse(sym.currency_symbol(), true).ok()).flatten();
    let delta = value.zip(old).map(|(now, was)| now - was).filter(|d| !d.is_zero());
    let mut field = AmountField::new(&l.amount, sym)
        .label(a.name.clone())
        .placeholder("Not recorded")
        .key(format!("networth/update/amount-{id}"))
        .select_all_on_focus().column(FIELD, 28.0);
    if first { field = field.autofocus(); }
    let mut look = k.clone();
    let changed = value.is_some() && (value != old || edited);
    if !l.amount.edit.focused {
        look.c.bg_base = if changed { theme::selected(k) } else { theme::group(k) };
    }
    if changed { look.ty.ui_compact = k.ty.ui_medium.lh(k.ty.ui_compact.line_height); }
    look.elevation = look.elevation.with_input([rune::Shadow {
        spread: 1.0, color: if changed { k.c.bg_accent.alpha(0.38) } else { k.c.border_base }, ..Default::default()
    }]);
    let input = field.build(&look, move |s: &mut App| line(s, id))
        .focus_ring(2.0, 1.0, k.c.bg_accent.alpha(0.4));
    let dash = || text("—").font(k.ty.ui).color(k.c.text_faint).align(Align::End);
    let previous = old.map_or_else(dash, |amount| {
        let old = MoneyText::new(amount, sym).muted().compact_if_huge();
        if a.is_liability() { old.owed() } else { old }.build(k)
    });
    let change = delta.map_or_else(dash, |amount| {
        let change = MoneyText::new(amount, sym).change().compact_if_huge().style(k.ty.ui_medium);
        if a.is_liability() { change.good_when_down() } else { change }.build(k)
    });
    let fresh = f.source
        .or_else(|| before.map(|snap| snap.id))
        .and_then(|sid| s.data.account_freshness_at(sid, id));
    let prior = s.data.previous_balance_before(ref_date, id, f.editing);
    let offered_matches_baseline =
        f.source.is_some() || value.is_none() || (before.is_some() && prior == value);
    let (meta_status, meta_short, meta_full) = super::freshness_copy::update_meta(
        fresh.as_ref(),
        f.source.is_some(),
        offered_matches_baseline,
        ref_date,
        edited,
        blank,
        value.is_some(),
        value.is_some() && value == prior,
    );
    let as_of = row()
        .w(AS_OF_WIDTH)
        .gap(8.0)
        .items_center()
        .children(meta_status.map(|st| super::freshness_copy::dot(k, st)))
        .child(text(meta_short).font(k.ty.small).color(if meta_status.is_some() { k.c.text_muted } else { k.c.text_faint }).single_line().truncate().grow(1.0).w(0.0).min_w(0.0).help(meta_full));
    let name = if a.archived { format!("{} · archived", a.name) } else { a.name.clone() };
    let fields = row().w_full().gap(GAP).items_center()
        .child(row().w(0.0).grow(1.0).min_w(0.0).items_center().gap(8.0)
            .child(badges::account(k, a.category, &a.name).glyph(16.0))
            .child(text(name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0).help(name)))
        .child(as_of)
        .child(previous.w(PREV_WIDTH).truncate())
        .child(input.w(FIELD))
        .child(change.w(CHANGE_WIDTH).truncate());
    let error = l.amount.error.as_ref().map(|e| {
        text(e.clone()).font(k.ty.small_medium).color(k.c.danger.fg).align(Align::End)
            .w(FIELD).mr(CHANGE_WIDTH + GAP).wrap().role("alert")
    });
    col().key(format!("networth/update/line-{id}")).w_full().px(PAD).py(4.0).gap(4.0).items_end()
        .child(fields).children(error)
}

fn preview(s: &App, k: &Kit, f: &UpdateBalances, before: Option<&Snapshot>) -> El {
    let sym = s.money_fmt();
    let mut panel = col().key("networth/update/preview").role("status")
        .child(text("New net worth").font(k.ty.small).color(k.c.text_muted));
    let Some(totals) = f.preview(&s.data) else {
        return panel.child(text("—").font(theme::display(20.0)).color(k.c.text_muted).label("Enter valid balances"));
    };
    let now = totals.net_worth;
    let mut figures = row().w_full().gap(8.0).items_center()
        .child(MoneyText::new(now, sym).whole().compact_if_huge().style(theme::display(20.0)).align_start().build(k)
            .help(now.format(sym)).shrink().truncate());
    let mut label = format!("New net worth {}", now.format(sym));
    if let Some(previous) = before {
        let delta = now - previous.totals(&s.data.accounts).net_worth;
        if !delta.is_zero() {
            let change = MoneyText::new(delta, sym).change().compact_if_huge().style(k.ty.ui_medium);
            let change = if delta.cents() % 100 == 0 { change.whole() } else { change };
            label.push_str(&format!(", {} since {}", delta.format_signed(sym), previous.date.short()));
            figures = figures.child(change.build(k).shrink().truncate());
        }
    }
    panel = panel.label(label.clone()).help(label);
    panel.child(figures)
}
