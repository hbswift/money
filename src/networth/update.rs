//! "Update balances": one amount per account, a date and a note; saving records a snapshot.
//! Also edits an existing snapshot (same form, opened from History).
//!
//! Built for doing monthly: the first amount has focus as it opens, each amount selects itself
//! when Tab reaches it (type to replace), Tab walks down the list, Enter saves. The list scrolls
//! inside the dialog; the buttons stay put. When accounts name places, the lines sit under the
//! same place headings as the accounts table, each with the sum of what is typed under it.

use rune::{Align, El, Tx, col, icon, row, text};
use rune_kit::Kit;

use crate::app::App;
use crate::model::places::group_by_place;
use crate::model::{AccountId, AccountKind, Date, Money, SnapshotId};
use crate::ui::theme::tabular;
use crate::ui::{AmountDraft, AmountField, DateDraft, DateInput, FormDialog, LabeledInput, MoneyText, TextDraft, icons};

/// One account's line in the form.
#[derive(Clone, Debug)]
pub struct BalanceLine {
    pub account: AccountId,
    pub amount: AmountDraft,
}

/// The form's state while the dialog is open.
#[derive(Clone, Debug, Default)]
pub struct UpdateBalances {
    /// The snapshot being edited; `None` records a new one.
    pub editing: Option<SnapshotId>,
    pub date: DateDraft,
    pub note: TextDraft,
    pub lines: Vec<BalanceLine>,
    /// A problem with the form as a whole.
    pub error: Option<String>,
}

impl UpdateBalances {
    /// The form for a new snapshot on `today`, or for editing `editing`, prefilled from `data`.
    pub fn new(data: &crate::model::Data, editing: Option<SnapshotId>, today: Date) -> UpdateBalances {
        let snap = editing.and_then(|id| data.snapshot(id));
        let lines = data
            .balance_form(editing)
            .into_iter()
            .map(|(account, amount)| BalanceLine { account, amount: AmountDraft::new(amount) })
            .collect();
        UpdateBalances {
            editing: snap.map(|s| s.id),
            date: DateDraft::new(snap.map_or(today, |s| s.date)),
            note: TextDraft::new(snap.map_or("", |s| s.note.as_str())),
            lines,
            error: None,
        }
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
            f.lines.push(BalanceLine { account, amount: AmountDraft::default() });
            f.lines.len() - 1
        }
    };
    &mut f.lines[i].amount
}

/// Mounts the dialog in `layer` while it's open.
pub fn dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.networth.update else { return };
    let d = &s.data;
    let sym = s.symbol();
    let date = DateInput::new(&f.date).label("Date").key("networth/update/date").build(k, layer, |s: &mut App| &mut form(s).date);
    let note = LabeledInput::new(&f.note, "Note")
        .placeholder("Optional")
        .key("networth/update/note")
        .build(k, |s: &mut App| &mut form(s).note);
    let top = row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(col().w(180.0).child(date))
        .child(col().grow(1.0).shrink().min_w(0.0).child(note));

    let replaced = f.date.date().and_then(|on| d.snapshot_replaced(f.editing, on));
    let mut list = col().key("networth/update/lines").w_full();
    let mut first = true;
    for kind in [AccountKind::Asset, AccountKind::Liability] {
        let lines: Vec<&BalanceLine> =
            f.lines.iter().filter(|l| d.account(l.account).is_some_and(|a| a.kind() == kind)).collect();
        if lines.is_empty() {
            continue;
        }
        let title = if kind == AccountKind::Asset { "Assets" } else { "Liabilities · amounts owed" };
        list = list.child(
            text(title).font(k.ty.small_medium).color(k.c.text_muted).pt(if first { 0.0 } else { 12.0 }).pb(2.0),
        );
        if !d.uses_places() {
            for l in lines {
                list = list.child(line_row(s, k, sym, l, first));
                first = false;
            }
            continue;
        }
        // The table's groups and order: a heading per place with the sum of what is typed
        // under it. Tab still walks straight down the amounts.
        for g in group_by_place(lines.iter().filter_map(|l| d.account(l.account))) {
            let of_group = |l: &&&BalanceLine| g.accounts.iter().any(|a| a.id == l.account);
            let typed: Money = lines.iter().filter(of_group).filter_map(|l| l.amount.parse(sym, true).ok()).sum();
            let half = if kind == AccountKind::Asset { "assets" } else { "liabilities" };
            list = list.child(
                row()
                    .key(format!("networth/update/place-{half}-{}", g.key()))
                    .w_full()
                    .gap(12.0)
                    .pt(8.0)
                    .pb(3.0)
                    .items_center()
                    .label(format!("{}, {}", g.title(), if kind == AccountKind::Liability { crate::ui::owed_words(typed, sym) } else { typed.format(sym) }))
                    .child(text(g.title().to_owned()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).shrink().min_w(0.0).single_line().truncate())
                    .child({
                        let total = MoneyText::new(typed, sym).muted().style(tabular(k.ty.ui));
                        // A place whose debts are in credit reads as a credit, not a loss.
                        if kind == AccountKind::Liability { total.owed() } else { total }.build(k).w(190.0).pr(9.0)
                    }),
            );
            for l in lines.iter().filter(of_group) {
                list = list.child(line_row(s, k, sym, l, first));
                first = false;
            }
        }
    }
    if first {
        list = list.child(text("No active accounts. Add an account first.").font(k.ty.ui).color(k.c.text_muted));
    }

    let editing = f.editing.and_then(|id| d.snapshot(id));
    let (title, description) = match editing {
        Some(snap) => ("Edit snapshot".to_owned(), format!("The balances recorded on {}.", snap.date.short())),
        None => (
            "Update balances".to_owned(),
            "Each account starts at its last recorded balance. Change the ones that moved.".to_owned(),
        ),
    };
    let submit = if replaced.is_some() { "Replace snapshot" } else { "Save snapshot" };
    let mut dialog = FormDialog::new("networth/update", title).open(true).description(description).width(540.0).field(top);
    if let Some(r) = replaced {
        dialog = dialog.field(replace_warning(k, r.date));
    }
    dialog
        .field(list)
        .error(f.error.clone())
        .submit(submit, |s: &mut App, _: &mut Tx| {
            s.submit_update_balances();
        })
        .on_cancel(|s: &mut App, _: &mut Tx| s.networth.update = None)
        .build(k, layer);
}

/// "Saving replaces the snapshot already on this date", shown before the user saves.
fn replace_warning(k: &Kit, on: Date) -> El {
    let ink = k.c.warning.fg;
    row()
        .key("networth/update/replaces")
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(8.0)
        .items_center()
        .radius(k.radius.md)
        .fill(k.c.warning.bg)
        .role("status")
        .child(icon(&icons::WARNING, 16.0).color(ink))
        .child(
            text(format!("There's already a snapshot on {}. Saving replaces its balances and note.", on.short()))
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
}

fn line_row(s: &App, k: &Kit, sym: &str, l: &BalanceLine, first: bool) -> El {
    let Some(a) = s.data.account(l.account) else { return col() };
    let id = l.account;
    let mut sub = a.category.label().to_owned();
    if a.archived {
        sub.push_str(" · archived");
    }
    let mut field = AmountField::new(&l.amount, sym)
        .label(a.name.clone())
        .placeholder("Not recorded")
        .key(format!("networth/update/amount-{id}"))
        .select_all_on_focus()
        .bare();
    if first {
        field = field.autofocus();
    }
    let input = field.build(k, move |s: &mut App| line(s, id));
    let mut cell = col().w(190.0).gap(4.0).child(input);
    if let Some(e) = &l.amount.error {
        cell = cell.child(text(e.clone()).font(k.ty.small_medium).color(k.c.danger.fg).align(Align::End).w_full().wrap().role("alert"));
    }
    row()
        .key(format!("networth/update/line-{id}"))
        .w_full()
        .gap(12.0)
        .py(5.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(
            col()
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(a.name.clone()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(text(sub).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
        )
        .child(cell)
}
