//! Milestones (issue #43): dates the person marks on net worth's history. Snapshots' other list:
//! every one of them, numbered as on the chart, with what was recorded that day. The form and
//! the confirmation are here too; the rules are in `model/milestones.rs`, the markers in
//! `ui/plot/events.rs`.
//!
//! Keys: `networth/milestones/…`, `networth/milestone-{id}`.

use rune::{Align, Cursor, El, Tx, col, el, row, text};
use rune_kit::{Kit, SegmentedControl, Switch};

use crate::app::App;
use crate::instant::{PickNow, switching};
use crate::model::accounts::HistoryEntry;
use crate::model::milestones::{Milestone, MilestoneErrors, MilestoneInput, Place, nearest_recorded};
use crate::model::{Date, MilestoneId};
use crate::ui::plot::{Event, event_ink};
use crate::ui::theme::{self, tabular};
use crate::ui::{ConfirmDialog, DateDraft, DateInput, EmptyState, FormDialog, LabeledInput, Layout, MoneyText, TextDraft, buttons, icons, section};

/// The lists of Net worth's Snapshots tab.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HistoryView {
    #[default]
    Snapshots,
    Milestones,
}

#[derive(Default)]
pub struct State {
    /// The chart is without them. For this session, as the chart's lines are.
    pub hidden: bool,
    /// Boxed, as the next one is: each test's stack holds the whole `App`, more than once.
    pub form: Option<Box<MilestoneForm>>,
    /// What a field writes to once its form is closed: the date writes again as it loses the focus.
    closed: Box<MilestoneForm>,
    pub removing: Option<MilestoneId>,
    /// The ones pressed on the chart, or just saved.
    pub chosen: Vec<MilestoneId>,
}

#[derive(Clone, Debug, Default)]
pub struct MilestoneForm {
    pub editing: Option<MilestoneId>,
    pub name: TextDraft,
    pub date: DateDraft,
    pub note: TextDraft,
}

impl App {
    /// Add milestone (`None`) or Edit milestone.
    pub fn open_milestone_form(&mut self, editing: Option<MilestoneId>) {
        let was = editing.and_then(|id| self.data.milestone(id));
        self.networth.milestones.form = Some(Box::new(MilestoneForm {
            editing: was.map(|m| m.id),
            name: TextDraft::new(was.map_or("", |m| &m.name)),
            date: DateDraft::new(was.map_or(self.today, |m| m.date)),
            note: TextDraft::new(was.map_or("", |m| &m.note)),
        }));
    }

    /// Saves the form and shows the milestone in the list, which says where it is when the chart
    /// can't; or goes to the first field to put right.
    pub fn save_milestone_form(&mut self, tx: &mut Tx) {
        let Some(f) = &mut self.networth.milestones.form else { return };
        let input = MilestoneInput { name: f.name.edit.text.clone(), date: f.date.date(), note: f.note.edit.text.clone() };
        let MilestoneErrors { name, date, note } = self.data.check_milestone(&input, self.today);
        (f.name.error, f.date.error, f.note.error) = (name, date, note);
        let fields = [(&f.name.error, "networth/milestones/name"), (&f.date.error, "networth/milestones/date"), (&f.note.error, "networth/milestones/note")];
        if let Some((_, field)) = fields.into_iter().find(|(e, _)| e.is_some()) {
            crate::ui::reveal_invalid_in_dialog(tx, "networth/milestones/form", None, field, field);
            return;
        }
        let editing = f.editing;
        self.networth.milestones.form = None;
        let saved = self.edit(|d| match editing {
            Some(id) => {
                d.update_milestone(id, &input);
                Some(id)
            }
            None => d.add_milestone(&input),
        });
        self.show_milestones(saved.into_iter().collect(), tx);
    }

    /// Removes the one asked about. The focus goes to the row that takes its place.
    pub fn remove_milestone_now(&mut self, tx: &mut Tx) {
        let Some(id) = self.networth.milestones.removing.take() else { return };
        self.networth.milestones.form = None;
        let at = self.data.milestones_in_order().iter().position(|m| m.id == id).unwrap_or(0);
        self.edit(|d| d.remove_milestone(id));
        let left = self.data.milestones_in_order();
        let next = left.get(at).or(left.last()).map_or("networth/milestones/add".to_owned(), |m| format!("networth/milestone-{}", m.id));
        tx.focus(next, tx.by_keys());
    }

    /// Goes to `ids` in the list, chosen, with the focus on the first.
    pub fn show_milestones(&mut self, ids: Vec<MilestoneId>, tx: &mut Tx) {
        if !listed(self) {
            self.show_networth_tab(super::Tab::Snapshots);
            self.networth.history_view = HistoryView::Milestones;
        }
        if let Some(first) = ids.first() {
            let key = format!("networth/milestone-{first}");
            tx.scroll_center_unless_visible_in_instant("networth/page", key.clone());
            tx.focus(key, tx.by_keys());
        }
        self.networth.milestones.chosen = ids;
        self.land_switch(tx);
    }
}

/// Whether the list is on screen. Before the first snapshot there are no tabs, and it is on the page.
fn listed(s: &App) -> bool {
    s.data.snapshots.is_empty() || (s.networth.tab == super::Tab::Snapshots && s.networth.history_view == HistoryView::Milestones)
}

/// Whether the list on screen has one chosen.
pub(crate) fn any_chosen(s: &App) -> bool {
    listed(s) && s.networth.milestones.chosen.iter().any(|id| s.data.milestone(*id).is_some())
}

/// The `Snapshots | Milestones` switch at the trailing edge of Net worth's view row.
pub(super) fn mode_switch(s: &App, k: &Kit) -> El {
    let labels = ["Snapshots", "Milestones"];
    SegmentedControl::new(&labels, Some(usize::from(s.networth.history_view == HistoryView::Milestones)))
        .width(Some(theme::segments_width(k, &labels)))
        .label("Snapshots view")
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            s.networth.history_view = if i == 1 { HistoryView::Milestones } else { HistoryView::Snapshots };
            s.networth.milestones.chosen.clear();
        })
        .build(&theme::segments(k))
        .key("networth/history-mode")
}

/// What the chart marks: every milestone within its snapshots, with its number in the list, and
/// the milestone each number is.
pub(super) fn marked(s: &App, k: &Kit) -> (Vec<Event>, Vec<MilestoneId>) {
    let all = s.data.milestones_in_order();
    let events = all.iter().enumerate().filter_map(|(i, m)| match s.data.milestone_place(m.date, s.today) {
        Place::Chart { at, past } if !s.networth.milestones.hidden => Some(Event { at, past, number: i + 1, name: m.name.clone(), color: event_ink(k, i + 1) }),
        _ => None,
    });
    (events.collect(), all.iter().map(|m| m.id).collect())
}

/// Why a milestone has no marker: `None` when it has one, or there is no chart to have it.
fn off_chart(place: Place) -> Option<&'static str> {
    match place {
        Place::Chart { .. } | Place::NoChart => None,
        Place::BeforeFirst => Some("Before your first snapshot, so it isn\u{2019}t on the chart."),
        Place::AfterLatest => Some("After your latest snapshot, so it isn\u{2019}t on the chart yet."),
        Place::Ahead => Some("This date hasn\u{2019}t come yet. Open it to change the date."),
    }
}

/// Net worth recorded that day; or that nothing was, and a near snapshot's figure with its own date.
fn recorded(s: &App, k: &Kit, history: &[HistoryEntry], date: Date, beside: bool) -> El {
    if date > s.today {
        return el();
    }
    let near = nearest_recorded(history, date);
    let figure = |h: &HistoryEntry| MoneyText::new(h.totals.net_worth, s.money_fmt()).whole().compact_if_huge();
    let small = |t: String| text(t).font(tabular(k.ty.small)).color(k.c.text_muted);
    let lines = if beside { col().w(248.0).items_end().gap(4.0) } else { col().w_full().gap(4.0) };
    if let Some(h) = near.filter(|h| h.date == date) {
        let amount = figure(h).style(k.ty.ui_medium).build(k).shrink_by(0.0);
        let label = small("Net worth".into()).single_line();
        return if beside { lines.child(amount).child(label) } else { lines.child(row().gap(8.0).items_center().child(label).child(amount)) };
    }
    let wrapped = |t: &str| {
        let line = small(t.into()).wrap();
        if beside { line.align(Align::End) } else { line }
    };
    let lines = lines.child(wrapped("Nothing recorded that day"));
    let Some(h) = near else { return lines };
    lines.child(wrapped(&format!("Nearest: {} on {}", figure(h).shown(), h.date.short())))
}

fn milestone_row(s: &App, k: &Kit, history: &[HistoryEntry], number: usize, m: &Milestone, beside: bool) -> El {
    let id = m.id;
    let chosen = s.networth.milestones.chosen.contains(&id);
    let inks = if chosen { theme::selected_inks(k) } else { k.clone() };
    let k = &inks;
    let place = s.data.milestone_place(m.date, s.today);
    let off = off_chart(place);
    let ink = if off.is_some() { k.c.text_muted } else { event_ink(k, number) };
    let badge = row().size(32.0, 32.0).center().radius(16.0).fill(ink.alpha(if k.dark { 0.16 } else { 0.1 }))
        .child(text(number.to_string()).font(tabular(k.ty.ui_medium)).color(ink).single_line());
    let what = col().grow(1.0).w(0.0).min_w(0.0).gap(4.0)
        .child(text(m.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).wrap_anywhere())
        .children((!m.note.is_empty()).then(|| text(m.note.clone()).font(k.ty.small).color(k.c.text_muted).wrap_anywhere()))
        .children(off.map(|t| text(t).font(k.ty.small).color(if place == Place::Ahead { k.c.warning.fg } else { k.c.text_muted }).wrap()))
        .children((!beside).then(|| recorded(s, k, history, m.date, false)));
    let line = row().key(format!("networth/milestone-{id}")).w_full().min_h(56.0).px(8.0).py(8.0).gap(12.0).items_center().radius(k.radius.md)
        .role("button").label(format!("Edit milestone {number}, {}", m.name)).a11y_selected(chosen).focusable(true).press_on_return()
        .cursor(Cursor::Pointer).hover_fill(k.c.hover)
        .on_press(move |s: &mut App, _: &mut Tx| s.open_milestone_form(Some(id)))
        .child(badge)
        .child(text(m.date.short()).font(tabular(k.ty.ui)).color(k.c.text_muted).single_line().w(96.0))
        .child(what)
        .children(beside.then(|| recorded(s, k, history, m.date, true)));
    let line = if chosen { line.fill(theme::selected(k)) } else { line };
    k.focus_ring(crate::ui::describe_row(line), 2.0, 0.0)
}

/// The list, in a column `width` wide.
pub(super) fn view(s: &App, k: &Kit, width: f32) -> El {
    let all = s.data.milestones_in_order();
    if all.is_empty() {
        return EmptyState::new("No milestones yet", "Mark the day you bought a home, paid off a loan or reached a savings target, and see it on your net worth history. Your balances stay as they are.")
            .icon(&icons::CALENDAR)
            .neutral_action("networth/milestones/add", "Add milestone", &icons::PLUS, |s: &mut App, _: &mut Tx| s.open_milestone_form(None))
            .build(k);
    }
    let history = s.networth.history_cache.get_or_compute(super::data_stamp(s), || s.data.history());
    let add = buttons::section_add("Add milestone").on_press(|s: &mut App, _: &mut Tx| s.open_milestone_form(None)).build(k).key("networth/milestones/add");
    let trailing = row().gap(16.0).items_center().children((history.len() > 1).then(|| show_switch(s, k))).child(add);
    let (n, beside) = (all.len(), width >= 700.0);
    let rows = all.into_iter().enumerate().map(|(i, m)| {
        theme::row_rule(k, el().key(format!("milestone-row-{}", m.id)).w_full().py(4.0).child(milestone_row(s, k, &history, i + 1, m, beside)), i + 1 == n)
    });
    let about = text("Dates you marked, in order. They never change a balance or a snapshot. For a target still ahead, use Goals in Projections.")
        .font(k.ty.small).color(k.c.text_muted).wrap();
    section(k, "networth/milestones", "Milestones", Some(trailing), col().w_full().gap(8.0).child(about).child(col().w_full().children(rows)))
}

/// The list on the page shown before the first snapshot, which has no tabs, when there are any.
pub(super) fn unrecorded(s: &App, k: &Kit, layout: Layout) -> Option<El> {
    (!s.data.milestones.is_empty()).then(|| view(s, k, layout.width))
}

fn show_switch(s: &App, k: &Kit) -> El {
    let toggle = || switching(|s: &mut App, _: &mut Tx| s.networth.milestones.hidden = !s.networth.milestones.hidden);
    let switch = Switch::new(!s.networth.milestones.hidden).label("Show milestones on the chart").hide_label()
        .on_toggle_tx(toggle()).build(k).key("networth/milestones/show");
    row().gap(8.0).min_h(24.0).items_center().child(switch)
        .child(text("Show on chart").font(k.ty.ui_medium).color(k.c.text_base).single_line().a11y_hidden().cursor(Cursor::Pointer).on_press(toggle()))
}

/// Add milestone beside the chart, on the views without the list's own.
pub(super) fn chart_action(s: &App, k: &Kit, narrow: bool) -> Option<El> {
    if s.read_only() || (s.networth.tab == super::Tab::Snapshots && s.networth.history_view == HistoryView::Milestones) {
        return None;
    }
    let add = buttons::section_add(if narrow { "Milestone" } else { "Add milestone" }).on_press(|s: &mut App, _: &mut Tx| s.open_milestone_form(None)).build(k);
    Some(add.label("Add milestone").key("networth/chart-milestone"))
}

fn form(s: &mut App) -> &mut MilestoneForm {
    let m = &mut s.networth.milestones;
    m.form.as_mut().unwrap_or(&mut m.closed)
}

pub(super) fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.networth.milestones.form {
        let name = LabeledInput::new(&f.name, "Name").placeholder("Paid off the car").key("networth/milestones/name").build(k, |s: &mut App| &mut form(s).name);
        let date = DateInput::new(&f.date).label("Date").key("networth/milestones/date")
            .build_with_change_and_submit(k, layer, |s: &mut App| &mut form(s).date, |_| {}, App::save_milestone_form);
        let note = LabeledInput::new(&f.note, "Note").placeholder("Optional").key("networth/milestones/note").build(k, |s: &mut App| &mut form(s).note);
        let mut d = FormDialog::new("networth/milestones/form", if f.editing.is_some() { "Edit milestone" } else { "Add milestone" })
            .in_book(s, k).width(440.0).open(true).field(name).field(date).field(note)
            .submit(if f.editing.is_some() { "Save changes" } else { "Save milestone" }, App::save_milestone_form)
            .on_cancel(|s: &mut App, _: &mut Tx| s.networth.milestones.form = None);
        if let Some(id) = f.editing {
            d = d.preview(row().child(buttons::build_danger(
                buttons::row_danger("Remove").on_press(move |s: &mut App, _: &mut Tx| s.networth.milestones.removing = Some(id)), k,
            ).key("networth/milestones/remove")));
        }
        d.build(k, layer);
    }
    if let Some(m) = s.networth.milestones.removing.and_then(|id| s.data.milestone(id)) {
        // Under the title, which can't break a name that is one long word.
        let which = col().w_full().gap(4.0)
            .child(text(m.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).wrap_anywhere())
            .child(text(m.date.short()).font(k.ty.small).color(k.c.text_muted));
        ConfirmDialog::new("networth/milestones/confirm", "Remove this milestone?", "Your snapshots and balances stay as they are.")
            .width(420.0).open(true).cancel_is_default().body(which)
            .confirm("Remove milestone", switching(|s: &mut App, tx: &mut Tx| s.remove_milestone_now(tx)))
            .on_cancel(|s: &mut App, _: &mut Tx| s.networth.milestones.removing = None)
            .build(k, layer);
    }
}
