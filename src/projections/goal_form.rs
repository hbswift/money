//! Add goal / Edit goal (window 43) and Delete "{name}"? (B6). A name, a fixed target, an
//! optional month (a popover with the month and the year, Clear month and Done), and the
//! asset accounts that count, with how many are chosen and their total.

use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Checkbox, Field, Kit};

use super::month_field::{MonthField, Pick};
use crate::app::App;
use crate::model::goals::{GoalErrors, GoalInput};
use crate::model::{AccountId, GoalId, Money};
use crate::ui::{AmountDraft, AmountField, ConfirmDialog, FormDialog, LabeledInput, MoneyText, TextDraft, icons, theme};

/// The goal form while open.
#[derive(Clone, Debug, Default)]
pub struct GoalForm {
    pub editing: Option<GoalId>,
    pub name: TextDraft,
    pub target: AmountDraft,
    pub by: Option<(i32, u32)>,
    /// The month popover's draft while open.
    pub month: Option<(i32, u32)>,
    pub accounts: Vec<AccountId>,
    pub errors: GoalErrors,
}

impl App {
    /// Add goal (`None`) or Edit goal.
    pub fn open_goal_form(&mut self, editing: Option<GoalId>) {
        let goal = editing.and_then(|id| self.data.goal(id)).cloned();
        let mut f = GoalForm { editing, ..GoalForm::default() };
        if let Some(g) = goal {
            f.name = TextDraft::new(&g.name);
            f.target = super::goals::draft(Some(g.target));
            f.by = g.by;
            f.accounts = g.accounts;
        }
        self.projections.goals.form = Some(f);
    }

    /// Save goal / Save changes.
    pub fn save_goal_form(&mut self) {
        let sym = self.currency_symbol().to_owned();
        let Some(f) = &mut self.projections.goals.form else { return };
        let target = if f.target.edit.text.trim().is_empty() { None } else { f.target.parse(&sym, true).ok() };
        let input = GoalInput { name: f.name.edit.text.clone(), target, by: f.by, accounts: f.accounts.clone() };
        let mut errors = self.data.check_goal(&input, f.editing);
        if !f.target.edit.text.trim().is_empty()
            && let Err(e) = f.target.parse(&sym, true)
        {
            errors.target = Some(e.to_string());
        }
        f.name.error = errors.name.clone();
        f.target.error = errors.target.clone();
        if !errors.is_empty() {
            f.errors = errors;
            f.name.edit.focused = f.name.error.is_some();
            return;
        }
        let editing = f.editing;
        self.projections.goals.form = None;
        match editing {
            Some(id) => self.edit(|d| d.update_goal(id, &input)),
            None => {
                let mut id = None;
                self.edit(|d| id = Some(d.add_goal(&input)));
            }
        }
    }

    pub fn delete_goal_now(&mut self) {
        let Some(id) = self.projections.goals.deleting.take() else { return };
        self.projections.goals.form = None;
        if self.projections.goals.open == Some(id) {
            self.projections.goals.open = None;
        }
        self.edit(|d| d.delete_goal(id));
    }
}

fn form(s: &mut App) -> &mut GoalForm {
    s.projections.goals.form.get_or_insert_with(Default::default)
}

/// The optional target month.
fn month_field(s: &App, k: &Kit, layer: &mut Vec<El>, f: &GoalForm) -> El {
    let years = s.data.goal_months().map_or((s.today.year(), s.today.year() + 40), |(a, b)| (a.year(), b.year()));
    MonthField { key: "projections/goal", label: "Target month", value: f.by, none: "No date", draft: f.month, years, clear: true }
        .build(k, layer, |s: &mut App, pick| {
            let seed = s.data.latest_snapshot().map_or(s.today, |x| x.date);
            let f = form(s);
            match pick {
                Pick::Toggle => f.month = if f.month.is_some() { None } else { Some(f.by.unwrap_or((seed.year(), seed.month()))) },
                Pick::Draft(month) => f.month = Some(month),
                Pick::Done => (f.by, f.month, f.errors.month) = (f.month, None, None),
                Pick::Clear => (f.by, f.month, f.errors.month) = (None, None, None),
                Pick::Close => f.month = None,
            }
        })
}

/// Count these accounts: the checkbox list, how many and their total.
fn accounts(s: &App, k: &Kit, f: &GoalForm) -> El {
    let sym = s.money_fmt();
    let snapshot = s.data.latest_snapshot();
    let mut ids: Vec<AccountId> = s.data.goal_accounts().map(|a| a.id).collect();
    for id in &f.accounts {
        if !ids.contains(id) { ids.push(*id); }
    }
    let mut checks = k.clone();
    checks.metrics.checkbox = Some(rune_kit::CheckboxColors {
        fill: k.c.bg_accent,
        border: k.c.bg_accent,
        mark: k.c.white,
        unchecked_border: Some(k.c.icon_muted),
        ..rune_kit::CheckboxColors::kit(k)
    });
    const ROW_HEIGHT: f32 = 32.0;
    let inset = 12.0;
    let mut list = col().w_full();
    let n = ids.len();
    for (i, id) in ids.iter().copied().enumerate() {
        let on = f.accounts.contains(&id);
        // A chosen account that is gone, or is now a debt, stays listed so it can be unticked.
        let a = s.data.account(id);
        let usable = a.is_some_and(|a| !a.is_liability());
        if a.is_none() && !on { continue }
        let label = a.map_or_else(|| "Removed account".to_owned(), |a| a.name.clone());
        let balance = if usable { snapshot.and_then(|x| x.balance(id)) } else { None };
        let name = match a {
            Some(a) if a.is_liability() => format!("{} (a debt: can\u{2019}t count)", a.name),
            Some(a) if a.archived => format!("{} (Archived)", a.name),
            _ => label.clone(),
        };
        let said = format!("Count {label}, {}", balance.map_or("Balance not recorded".to_owned(), |b| b.format(sym)));
        let check = Checkbox::new(on).disabled(crate::ui::edits::locked()).label(said).hide_label().on_toggle(move |s: &mut App| {
            let f = form(s);
            if let Some(p) = f.accounts.iter().position(|x| *x == id) { f.accounts.remove(p); } else { f.accounts.push(id); }
            f.errors.accounts = None;
        }).build(&checks).key(format!("projections/goal/account-{id}"));
        let mut line = row().w_full().h(ROW_HEIGHT).px(inset).gap(12.0).items_center()
            .child(check)
            .child(a.map_or_else(|| el().w(16.0), |a| crate::ui::badges::account(k, a.category, &a.name).glyph(16.0)))
            .child(text(name).font(k.ty.ui).color(k.c.text_base).single_line().truncate().grow(1.0).w(0.0))
            .child(match balance {
                Some(b) => MoneyText::new(b, sym).style(theme::tabular(k.ty.ui)).build(k),
                None if usable => text("Balance not recorded").font(k.ty.small).color(k.c.text_muted),
                None => el(),
            });
        if on { line = line.fill(theme::selected(k)); }
        list = list.child(theme::row_rule(k, line, i + 1 == n));
    }
    let shown = n.min(5) as f32 * ROW_HEIGHT;
    let boxed = el().w_full().h(shown + 2.0).radius(k.radius.lg).border(1.0, k.c.border_weak).clip_rounded(k.radius.lg)
        .scroll(rune::ScrollSpec::default()).child(list.role("group").label("Count these accounts"));
    // What the rows show: an account that is gone or now a debt counts for nothing here.
    let picked: Vec<Option<Money>> = f.accounts.iter().filter(|id| s.data.account(**id).is_some_and(|a| !a.is_liability())).map(|id| snapshot.and_then(|x| x.balance(*id))).collect();
    let total = if picked.is_empty() { None } else { picked.iter().copied().sum::<Option<Money>>() };
    let total_words = match (picked.is_empty(), total) {
        (true, _) => "\u{2014}".to_owned(),
        (false, Some(t)) => t.format(sym),
        (false, None) => "Balance not recorded".to_owned(),
    };
    let snap = snapshot.map_or(String::new(), |x| format!("{} {} snapshot", x.date.month_short(), x.date.day()));
    let mut c = col().w_full().gap(4.0)
        .child(row().w_full().items_center()
            .child(text("Count these accounts").font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
            .child(text(snap).font(k.ty.small).color(k.c.text_muted)))
        .child(boxed)
        .child(row().w_full().px(inset).items_center().role("status")
            .child(text(format!("{} selected", f.accounts.len())).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0))
            .child(text(total_words).font(theme::tabular(k.ty.ui_medium)).color(k.c.text_base)));
    if let Some(e) = &f.errors.accounts {
        c = c.child(text(e.clone()).font(k.ty.small).color(k.c.danger.fg).role("alert"));
    }
    c
}

pub fn dialogs(s: &App, k: &Kit, layer: &mut Vec<El>) {
    if let Some(f) = &s.projections.goals.form {
        let sym = s.money_fmt();
        let title = if f.editing.is_some() { "Edit goal" } else { "Add goal" };
        let name = LabeledInput::new(&f.name, "Name").placeholder("Goal name").key("projections/goal/name")
            .build(k, |s: &mut App| &mut form(s).name);
        let amount = AmountField::new(&f.target, sym).label("Target amount").placeholder("0.00").key("projections/goal/target").select_all_on_focus()
            .build(k, |s: &mut App| &mut form(s).target);
        let month = Field::new().label("Target month (optional)").control(month_field(s, k, layer, f))
            .error_opt(f.errors.month.as_deref()).build(k);
        let fixed = match s.data.currency().map(|c| c.code) {
            None | Some("USD") => "Targets stay fixed in dollars.".to_owned(),
            Some(code) => format!("Targets stay fixed in {code}."),
        };
        let note = row().w_full().gap(8.0).items_start()
            .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted))
            .child(text(format!("{fixed} Goals can share accounts, so Money never adds their balances together.")).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0));
        let mut d = FormDialog::new("projections/goal", title).in_book(s, k).width(467.0).open(true)
            .privacy(crate::ui::privacy::dialog_notice(s, k, "projections/goal"))
            .field(name)
            .field(row().w_full().gap(16.0).items_start().child(col().grow(1.0).w(0.0).child(amount)).child(month.grow(1.0).w(0.0)))
            .field(accounts(s, k, f))
            .field(note)
            .submit(if f.editing.is_some() { "Save changes" } else { "Save goal" }, |s: &mut App, _: &mut Tx| s.save_goal_form())
            .on_cancel(|s: &mut App, _: &mut Tx| s.projections.goals.form = None);
        if let Some(id) = f.editing {
            d = d.preview(row().child(crate::ui::buttons::build_danger(
                crate::ui::buttons::row_danger("Delete").on_press(move |s: &mut App, _: &mut Tx| s.projections.goals.deleting = Some(id)),
                k,
            ).key("projections/goal/delete")));
        }
        d.build(k, layer);
    }
    if let Some(g) = s.projections.goals.deleting.and_then(|id| s.data.goal(id)) {
        ConfirmDialog::new("projections/goal-delete", format!("Delete \u{201c}{}\u{201d}?", g.name), "Only this goal will be removed. Your accounts, balances and other goals won\u{2019}t change.")
            .width(420.0).open(true).cancel_is_default()
            .confirm("Delete goal", crate::instant::switching(|s: &mut App, _: &mut Tx| s.delete_goal_now()))
            .on_cancel(|s: &mut App, _: &mut Tx| s.projections.goals.deleting = None)
            .build(k, layer);
    }
}
