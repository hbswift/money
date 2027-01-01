//! The rest of the Retirement page: which accounts count and how each is taxed, other income
//! in retirement (with its dialog), every year of the test as a table, and the assumptions in
//! plain words.
//!
//! Keys: `retirement/accounts` (rows `retirement/account-{id}`, `…/counts`, `…/tax`),
//! `retirement/incomes` (rows `retirement/income-{id}`, `retirement/incomes/add`),
//! `retirement/income-form` (`/name`, `/monthly`, `/who`, `/from`, `/to`, `/taxed`,
//! `/remove`), `retirement/years` (rows `retirement/year-{year}`), `retirement/assumptions`.

use crate::instant::PickNow;
use crate::ui::edits::OffWhenLocked;
use rune::{Align, Cursor, El, Tx, col, row, text};
use rune_kit::{Checkbox, Field, Kit, SegmentedControl};

use crate::app::App;
use crate::model::projection::format_rate;
use crate::model::retire::{Answer, Income, TaxTreatment};
use crate::model::{AccountId, Money};
use crate::ui::theme::{row_rule, tabular, tint};
use crate::ui::{AmountDraft, AmountField, FormDialog, LabeledInput, MoneyText, TextDraft, buttons, section};

/// The add / edit income dialog's state.
#[derive(Clone, Debug, Default)]
pub struct IncomeForm {
    pub editing: Option<u64>,
    pub name: TextDraft,
    pub monthly: AmountDraft,
    /// Whose age the ages below are: 0 (you) or 1 (your partner).
    pub person: usize,
    pub from: TextDraft,
    /// Blank: for life.
    pub to: TextDraft,
    pub taxed: bool,
}

fn form(s: &mut App) -> &mut IncomeForm {
    s.retirement.income_form.get_or_insert_with(IncomeForm::default)
}

impl App {
    pub fn open_add_income(&mut self) {
        self.retirement.income_form = Some(IncomeForm { taxed: true, ..IncomeForm::default() });
    }

    pub fn open_edit_income(&mut self, id: u64) {
        let Some(i) = self.data.retire.incomes.iter().find(|i| i.id == id) else { return };
        self.retirement.income_form = Some(IncomeForm {
            editing: Some(id),
            name: TextDraft::new(&i.name),
            monthly: AmountDraft::new(Some(i.monthly)),
            person: i.person,
            from: TextDraft::new(&i.from_age.to_string()),
            to: TextDraft::new(&i.to_age.map(|a| a.to_string()).unwrap_or_default()),
            taxed: i.taxed,
        });
    }

    /// Validates the income form; if it's good, saves the line and closes the dialog.
    pub fn submit_income(&mut self) -> bool {
        let symbol = self.currency_symbol().to_owned();
        let Some(f) = self.retirement.income_form.as_mut() else { return false };
        let name = f.name.require("Enter a name, like Social Security.");
        let monthly = f.monthly.validate(&symbol, false);
        let age = |d: &mut TextDraft| match d.value().parse::<u32>() {
            Ok(a) if (1..=120).contains(&a) => {
                d.error = None;
                Some(a)
            }
            _ => {
                d.error = Some("Enter an age from 1 to 120.".to_owned());
                None
            }
        };
        let from = age(&mut f.from);
        let to = if f.to.value().is_empty() {
            f.to.error = None;
            Some(None)
        } else {
            age(&mut f.to).map(Some)
        };
        let (Some(name), Some(monthly), Some(from), Some(to)) = (name, monthly, from, to) else { return false };
        if to.is_some_and(|t| t <= from) {
            f.to.error = Some("Enter a later age than it starts at, or leave it empty for life.".to_owned());
            return false;
        }
        let (editing, person, taxed) = (f.editing, f.person, f.taxed);
        self.edit(|d| {
            let id = editing.unwrap_or_else(|| d.new_id());
            let line = Income { id, name, monthly, person, from_age: from, to_age: to, taxed };
            match d.retire.incomes.iter_mut().find(|i| i.id == id) {
                Some(i) => *i = line,
                None => d.retire.incomes.push(line),
            }
        });
        self.retirement.income_form = None;
        self.retirement.hover = None;
        true
    }

    pub fn remove_income(&mut self) {
        let Some(id) = self.retirement.income_form.take().and_then(|f| f.editing) else { return };
        self.edit(|d| d.retire.incomes.retain(|i| i.id != id));
    }

    /// Ticks or unticks an account for retirement.
    pub fn set_counts_toward_retirement(&mut self, id: AccountId, on: bool) {
        self.set_retirement(|r| {
            r.counted.retain(|(a, _)| *a != id);
            r.counted.push((id, on));
        });
    }

    /// Says how withdrawals from an account are taxed (asked for on this page).
    pub fn set_tax_treatment(&mut self, id: AccountId, kind: TaxTreatment) {
        if self.data.account(id).is_some_and(|a| a.tax != Some(kind)) {
            self.edit(|d| {
                if let Some(a) = d.accounts.iter_mut().find(|a| a.id == id) {
                    a.tax = Some(kind);
                }
            });
            self.retirement.hover = None;
        }
    }
}

/// The tick-list: every asset, whether it counts toward retirement, how it is taxed when
/// money is taken out (a guess until it's set), and what it holds now.
pub fn accounts(s: &App, k: &Kit, width: f32, layout: crate::ui::Layout) -> El {
    let (d, sym) = (&s.data, s.money_fmt());
    let latest = d.latest_snapshot();
    const LABEL_INSET: f32 = 24.0;
    const TAX: f32 = 320.0;
    const BALANCE: f32 = 104.0;
    const GAP: f32 = 16.0;
    const HINT: f32 = 48.0;
    let name_w = crate::ui::section_body_width(width) - LABEL_INSET - 2.0 * GAP - (TAX + 8.0 + HINT) - BALANCE;
    let fits = |name: &str| rune::text::measure(name, &[], k.ty.text_small, None).0 <= name_w;
    // A name too long to sit beside the tax choice sends the choices below, as in a small window.
    let wide = width >= 730.0
        && (!layout.roomy() || d.retirement_accounts().iter().filter(|a| d.counts_toward_retirement(a)).all(|a| fits(&a.name)));
    let total = d.retirement_counted();
    let mut rows: Vec<El> = Vec::new();
    for a in d.retirement_accounts() {
        let id = a.id;
        let on = d.counts_toward_retirement(a);
        let balance = latest.and_then(|x| x.balance(id)).unwrap_or_default();
        let tick = Checkbox::new(on).disabled(crate::ui::edits::locked())
            .label(a.name.clone())
            .description(match (a.place(), a.archived) {
                // Archived, but it still has a balance: the plan starts from it unless unticked.
                (_, true) => format!("{} \u{b7} archived, still has a balance", a.category.label()),
                (Some(p), false) => format!("{} \u{b7} {p}", a.category.label()),
                (None, false) => a.category.label().to_owned(),
            })
            .on_toggle(move |s: &mut App| {
                let now = s.data.account(id).is_some_and(|a| s.data.counts_toward_retirement(a));
                s.set_counts_toward_retirement(id, !now);
            })
            .build(k)
            .key(format!("retirement/account-{id}/counts"));
        let kind = a.tax_treatment();
        let labels: Vec<&str> = TaxTreatment::ALL.iter().map(|t| t.label()).collect();
        let tax = SegmentedControl::new(&labels, TaxTreatment::ALL.iter().position(|t| *t == kind)).off_when_locked()
            .label(format!("{}: how it is taxed", a.name))
            .width(Some(TAX))
            .on_pick_now(move |s: &mut App, i: usize, _: &mut Tx| {
                if let Some(t) = TaxTreatment::ALL.get(i) {
                    s.set_tax_treatment(id, *t);
                }
            })
            .build(&crate::ui::theme::segments(k))
            .key(format!("retirement/account-{id}/tax"));
        let guessed = a.tax.is_none() && on;
        let amount = MoneyText::new(balance, sym).whole().compact_if_huge().style(tabular(k.ty.ui)).build(k).w(BALANCE);
        let amount = if on { amount } else { amount.opacity(0.45) };
        // Keep each amount on the same line as its account. Only the tax
        // choice moves below at narrower widths.
        let amount = amount.key(format!("retirement/account-{id}/balance"));
        let mut name = row().w_full().gap(GAP).items_center()
            .child(col().grow(1.0).w(0.0).min_w(0.0).child(tick));
        let mut details = col().key(format!("retirement/account-{id}"))
            .w_full().min_h(48.0).py(4.0).gap(4.0).justify_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak);
        if on && wide {
            let hint = if guessed { text("a guess").font(k.ty.small).color(k.c.text_muted) } else { rune::el() };
            name = name.child(row().gap(8.0).items_center().child(tax).child(hint.w(HINT)));
            details = details.child(name.child(amount));
        } else {
            details = details.child(name.child(amount));
            if on {
                let mut choice = row().pl(LABEL_INSET).child(tax);
                // With more room the hint is there wherever the choice is.
                if layout.roomy() && guessed {
                    choice = choice.gap(8.0).items_center().child(text("a guess").font(k.ty.small).color(k.c.text_muted));
                }
                details = details.child(choice);
            }
        }
        rows.push(details);
    }
    let footer = row()
        .key("retirement/counted-total")
        .w_full()
        .h(36.0)
        .gap(GAP)
        .items_center()
        .fill(tint(k))
        .label(format!("Counted toward retirement: {}", total.format(sym)))
        .child(text("Counted toward retirement").font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).pl(4.0))
        .child(MoneyText::new(total, sym).whole().compact_if_huge().style(tabular(k.ty.ui_medium)).build(k).w(BALANCE));
    let note = text("Tick what you would live on: usually not the house or the car. Debts aren't counted; put their payments in what you spend. How each account is taxed starts as a guess from its kind and name.")
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap();
    section(k, "retirement/accounts", "What counts toward retirement", None, col().w_full().gap(8.0).child(col().w_full().children(rows).child(footer)).child(note))
        .focusable(true).tab_index(-1).role("group").label("What counts toward retirement")
}

/// "from 67, for life · taxed".
fn income_words(s: &App, i: &Income) -> String {
    let whose = if s.retirement_preview().people.len() > 1 { if i.person == 1 { "your partner is " } else { "you are " } } else { "" };
    let span = match i.to_age {
        Some(to) => format!("from when {whose}{} until {to}", i.from_age),
        None => format!("from when {whose}{}, for life", i.from_age),
    };
    let span = if whose.is_empty() { span.replace("from when ", "from ") } else { span };
    format!("{span} \u{b7} {}", if i.taxed { "taxed as income" } else { "not taxed" })
}

/// `width`: the list's own, which in a large window is a column beside another list.
pub fn incomes(s: &App, k: &Kit, width: f32, layout: crate::ui::Layout) -> El {
    let sym = s.money_fmt();
    let add = buttons::section_add("Add income").on_press(|s: &mut App, _: &mut Tx| s.open_add_income()).build(k).key("retirement/incomes/add");
    let lines = &s.data.retire.incomes;
    if lines.is_empty() {
        let none = text("Nothing yet. Add what will come in each month once it starts: Social Security, a pension, rent, part-time work. In today's money; it rises with inflation.")
            .font(k.ty.ui)
            .color(k.c.text_muted)
            .wrap();
        return section(k, "retirement/incomes", "Other income in retirement", Some(add), none);
    }
    // What a row leaves its name and words on one line: the card's padding, the amount, "a
    // month" and the gaps between them come off. With more room, once any row's don't fit,
    // every row has its words under the name, in full.
    let room = crate::ui::section_body_width(width) - (104.0 + 52.0) - 3.0 * 12.0;
    let measure = |t: &str| rune::text::measure(t, &[], k.ty.ui, None).0.ceil();
    let under = layout.roomy()
        && lines.iter().any(|i| measure(&i.name) + measure(&format!("\u{b7} {}", income_words(s, i))) > room);
    let rows = lines.iter().enumerate().map(|(index, i)| {
        let id = i.id;
        let name = text(i.name.clone()).font(k.ty.ui).color(k.c.text_base).single_line().truncate();
        let row = row()
            .key(format!("retirement/income-{id}"))
            .w_full()
            .gap(12.0)
            .items_center()
            .hover_fill(k.c.hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true).press_on_return()
            .label(format!("{}, {} a month, {}", i.name, i.monthly.format(sym), income_words(s, i)))
            .help("Edit income")
            .on_press(move |s: &mut App, _: &mut Tx| s.open_edit_income(id));
        let row = if under {
            row.min_h(36.0).py(8.0).child(crate::ui::layout::words_under(k, name, income_words(s, i)))
        } else {
            row.h(36.0).child(name.shrink().min_w(0.0))
                .child(text(format!("\u{b7} {}", income_words(s, i))).font(k.ty.ui).color(k.c.text_muted).single_line().truncate().grow(1.0).shrink().min_w(0.0))
        };
        let row = row.child(MoneyText::new(i.monthly, sym).style(tabular(k.ty.ui)).build(k).w(104.0))
            .child(text("a month").font(k.ty.small).color(k.c.text_muted).w(52.0));
        k.focus_ring(row_rule(k, row, index + 1 == lines.len()), 2.0, 1.0)
    });
    section(k, "retirement/incomes", "Other income in retirement", Some(add), col().w_full().children(rows))
}

pub fn income_dialog(s: &App, k: &Kit, layer: &mut Vec<El>) {
    let Some(f) = &s.retirement.income_form else { return };
    let editing = f.editing.is_some();
    let name = LabeledInput::new(&f.name, "Name").placeholder("Social Security").key("retirement/income-form/name").build(k, |s: &mut App| &mut form(s).name);
    let monthly = AmountField::new(&f.monthly, s.money_fmt())
        .label("A month")
        .help("In today's money, before any tax. It rises with inflation.")
        .key("retirement/income-form/monthly")
        .build(k, |s: &mut App| &mut form(s).monthly);
    let from = LabeledInput::new(&f.from, "From age").placeholder("67").key("retirement/income-form/from").build(k, |s: &mut App| &mut form(s).from);
    let to = LabeledInput::new(&f.to, "Until age").placeholder("For life").key("retirement/income-form/to").build(k, |s: &mut App| &mut form(s).to);
    let taxed = Checkbox::new(f.taxed).disabled(crate::ui::edits::locked())
        .label("Taxed as income")
        .description(format!("It loses {}%, the rate for money taxed as income.", format_rate(s.data.retire.income_tax_bp)))
        .on_toggle(|s: &mut App| {
            let f = form(s);
            f.taxed = !f.taxed;
        })
        .build(k)
        .key("retirement/income-form/taxed");
    let mut d = FormDialog::new("retirement/income-form", if editing { "Edit income" } else { "Add income in retirement" }).open(true).width(440.0).privacy(crate::ui::privacy::dialog_notice(s, k, "retirement/income-form")).field(name).field(monthly);
    if s.retirement_preview().people.len() > 1 {
        let who = SegmentedControl::new(&["Your age", "Your partner's age"], Some(f.person.min(1))).off_when_locked()
            .label("The ages are")
            .width(None)
            .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| form(s).person = i)
            .build(&crate::ui::theme::segments(k))
            .key("retirement/income-form/who");
        d = d.field(Field::new().label("The ages are").control(who).build(k));
    }
    d = d.field(row().w_full().gap(12.0).items_start().child(col().grow(1.0).w(0.0).child(from)).child(col().grow(1.0).w(0.0).child(to))).field(taxed);
    if editing {
        let remove = buttons::build_danger(
            buttons::form_danger("Remove income").on_press(|s: &mut App, _: &mut Tx| s.remove_income()),
            k,
        )
        .key("retirement/income-form/remove");
        d = d.field(row().w_full().pt(12.0).border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak).child(remove));
    }
    d.submit(if editing { "Save" } else { "Add income" }, |s: &mut App, _: &mut Tx| {
        s.submit_income();
    })
    .on_cancel(|s: &mut App, _: &mut Tx| s.retirement.income_form = None)
    .build(k, layer);
}

/// Every year of the test at the ages asked for, in today's money.
pub fn years(s: &App, k: &Kit, a: &Answer, width: f32) -> El {
    let sym = s.money_fmt();
    const W: f32 = 100.0;
    let (wide, mid) = (width >= 760.0, width >= 600.0);
    let h = |t: &str| text(t.to_owned()).font(k.ty.small).color(k.c.text_muted).w(W).grow(1.0).align(Align::End).single_line();
    let mut head = row().key("retirement/years-head").role("group").label("Year by year")
        .focusable(true).tab_index(-1).w_full().py(4.0).gap(8.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak).child(
        text("Year \u{b7} age").font(k.ty.small).color(k.c.text_muted).w(112.0),
    );
    head = head.child(h("Start of year"));
    if mid {
        head = head.child(h("Spending")).child(h("Other income"));
    }
    if wide {
        head = head.child(h("Tax"));
    }
    head = head.child(h("Taken out")).child(h("End of year"));
    let n = a.asked.rows.len();
    let rows = a.asked.rows.iter().enumerate().map(|(i, y)| {
        let money = |m: Money, muted: bool| {
            let t = MoneyText::new(m, sym).whole().compact_if_huge().style(tabular(k.ty.ui));
            if muted { t.muted() } else { t }.build(k).w(W).grow(1.0)
        };
        let ages = y.ages.iter().map(u32::to_string).collect::<Vec<_>>().join(" & ");
        let short = !sym.is_hidden() && !y.unmet.is_zero();
        let first_retired = y.retired && (i == 0 || !a.asked.rows[i - 1].retired);
        let mut r = row()
            .key(format!("retirement/year-{}", y.year))
            .w_full()
            .h(28.0)
            .gap(8.0)
            .items_center()
            .label(format!("{}, age {ages}: {} at the end{}", y.year, y.end.format(sym), if short { ", short" } else { "" }))
            .child(text(format!("{} \u{b7} {ages}", y.year)).font(tabular(k.ty.ui)).color(if short { k.c.warning.fg } else { k.c.text_base }).w(112.0).single_line())
            .child(money(y.start, false));
        if mid {
            r = r.child(money(y.spending, !y.retired)).child(money(y.income, true));
        }
        if wide {
            r = r.child(money(y.tax, true));
        }
        r = r.child(money(y.withdrawn, !y.retired)).child(money(y.end, false));
        if first_retired {
            r = r.fill(tint(k));
        }
        row_rule(k, r, i + 1 == n)
    });
    let note = text("In today's money. The tinted row is the first retired year; before it the accounts grow as in Projections. A year in amber couldn't be paid in full.")
        .font(k.ty.small)
        .color(k.c.text_muted)
        .wrap();
    section(k, "retirement/years", "Year by year", None, col().w_full().gap(8.0).child(col().w_full().child(head).children(rows)).child(note))
}

/// How money taxed on gains is taxed: only its gain, with how much of today's balance has a
/// known cost (`model::retire`, Cost basis).
fn gains_words(s: &App) -> String {
    let sym = s.money_fmt();
    let base = "The rate on gains is taken only on the gain in what comes out: the share of an account that isn\u{2019}t its cost. Money paid in before retirement adds to the cost; growth doesn\u{2019}t.";
    if sym.is_hidden() {
        return base.to_owned();
    }
    let (balance, cost) = s.data.retirement_gains_cost();
    let known = if balance.is_zero() {
        "No counted account holds money taxed on gains now.".to_owned()
    } else if cost.is_zero() {
        format!("None of the {} in accounts taxed on gains has a known cost, so all of it is treated as gain. Add a cost to a holding on its account\u{2019}s page to count it.", balance.format_whole(sym))
    } else if cost >= balance {
        format!("All of the {} in accounts taxed on gains has a known cost from its holdings.", balance.format_whole(sym))
    } else {
        format!("Of the {} in accounts taxed on gains, {} has a known cost from its holdings; the rest is treated as gain.", balance.format_whole(sym), cost.format_whole(sym))
    };
    format!("{base} {known}")
}

/// What the test assumes, in plain words.
pub fn assumptions(s: &App, k: &Kit, answer: Option<&Answer>) -> El {
    let r = s.retirement_preview();
    let scenario = s.data.retirement_scenario().map(|x| x.name.clone()).unwrap_or_else(|| "the first scenario".to_owned());
    let pct = |bp: i32| format!("{}%", format_rate(bp));
    let mut lines = vec![
        format!("Until retirement each counted account grows at its rate in the {scenario} scenario and gets that scenario's monthly amount, as on Projections. With two people, the household is retired once both are."),
        format!("After retirement everything grows {} a year. Each year's spending is taken out at the start of the year, and what is left grows.", pct(r.growth_after_bp)),
        format!("Spending and other income rise {} a year with inflation; every figure here is in today's money.", pct(r.inflation_bp)),
        format!(
            "Money is spent in a fixed order: accounts taxed on gains first ({} of the gain is lost to tax), then those taxed as income ({} of it all), then untaxed money. To leave a dollar after tax, more than a dollar is taken out.",
            pct(r.gains_tax_bp),
            pct(r.income_tax_bp)
        ),
        "Retirement uses the rates you enter here. It doesn’t use Pay’s tax tables. A traditional 401(k) or IRA is usually taxed as income, a brokerage account on gains, and a Roth, HSA or cash account is usually untaxed.".to_owned(),
        gains_words(s),
        "There are no tax brackets, required withdrawals, penalties for early withdrawal or changes in the law here.".to_owned(),
        format!("The money has to pay for every year until the youngest of you is {}. Income beyond a year's spending isn't saved. Debts never count; the house and the car count only if you tick them. An overdrawn account counts as nothing: it isn't taken off the others.", r.end_age),
        "This is an estimate to think with, not financial or tax advice.".to_owned(),
    ];
    if let Some(a) = answer {
        let fp = a.four_percent;
        let sym = s.money_fmt();
        let check = if sym.is_hidden() {
            String::new()
        } else {
            let c = match (fp.enough(), a.asked.lasts()) {
                _ if !a.asked.tested() => "There’s no retired year to compare.",
                (true, true) => "Both estimates suggest you have enough.",
                (false, false) => "Both estimates show a shortfall.",
                (true, false) => "This rule suggests you have enough, but the yearly plan runs short.",
                (false, true) => "This rule suggests a shortfall, but the yearly plan covers every year.",
            };
            format!(" {c}")
        };
        lines.insert(0, format!(
            "The 4% rule, as a cross-check: 25 times a year's spending is {}. Your projected savings at retirement are {}.{} The rule leaves out taxes, other income and how long the money must last.",
            fp.needs.format_whole(sym), fp.has.format_whole(sym), check
        ));
    }
    let items = lines.into_iter().map(|l| {
        row()
            .w_full()
            .gap(8.0)
            .items_start()
            .child(text("\u{2022}").font(k.ty.ui).color(k.c.text_muted))
            .child(text(l).font(k.ty.ui).color(k.c.text_muted).wrap().grow(1.0).shrink().min_w(0.0))
    });
    section(k, "retirement/assumptions", "What this assumes", None, col().w_full().gap(4.0).children(items))
        .focusable(true).tab_index(-1).role("group").label("What this assumes")
}
