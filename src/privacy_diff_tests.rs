//! Differential two-book privacy tests and targeted regression checks for Round 1 findings:
//! sign/colour/copy parity, Flow vertical spacing, kill-buffer blocking, context-menu paste,
//! forward delete, currency-prefix hiding, mid-exit dialog settling, CSV Match columns sample
//! masking, and mask-off non-sheet dialog gap parity.

use rune::{Key, KeyEvent, Mods, Runtime};

use super::leak_tests::collect_frame_strings;
use crate::app::{App, Route};
use crate::model::budgets::{Cadence as BudgetCadence, Target as BudgetTarget};
use crate::model::expenses::BillInput;
use crate::model::goals::GoalInput;
use crate::model::holdings::{HoldingInput, Quantity};
use crate::model::income::ReceiptInput;
use crate::model::pay::{Frequency, LineKind, PayLine, Value as PayValue};
use crate::model::retire::{Income as RetireIncome, Retiree};
use crate::model::schedules::{Cadence, PayLink, ScheduleInput};
use crate::model::tiers::{AssetClass, Breakdown, ClassSplit, Tier};
use crate::model::{AccountCategory as C, Assumption, Balance, Data, Date, MASK, Money, demo};
use crate::testutil::{DT, boxed_runtime, frames, press, type_text};

fn d(y: i32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap_or_else(demo::today)
}

/// Builds two structurally identical books with opposite financial outcomes so any leak of
/// sign, direction, status colour, verdict copy, or proportional geometry shows up as a diff.
fn differential_pair() -> (Data, Data) {
    let build = |adverse: bool| {
        let mut data = Data::new_file();
        let chk = data.add_account("Checking", C::Cash);
        let inv = data.add_account("Brokerage", C::Investment);
        let mort = data.add_account("Mortgage", C::Mortgage);
        let card = data.add_account("Visa", C::CreditCard);
        // Customized debt tier (Visa moved to Investable) to exercise tier footnotes & Choices.
        if let Some(a) = data.accounts.iter_mut().find(|a| a.id == card) {
            a.breakdown = Some(Breakdown { starts_at: Some(Tier::Investable), asset_class: None, split: None });
        }
        if let Some(a) = data.accounts.iter_mut().find(|a| a.id == inv) {
            a.breakdown = Some(Breakdown {
                starts_at: None,
                asset_class: Some(AssetClass::Taxable),
                split: Some(ClassSplit { second_class: AssetClass::Cash, share_bps: 3000 }),
            });
        }

        let bal = |account, cents| Balance { account, amount: Money::from_cents(cents), by: Default::default() };
        if !adverse {
            data.upsert_snapshot(d(2026, 10, 1), "", vec![
                bal(chk, 4_000_000), bal(inv, 140_000_000), bal(mort, 20_000_000), bal(card, 200_000),
            ]);
            data.upsert_snapshot(d(2026, 11, 1), "", vec![
                bal(chk, 4_500_000), bal(inv, 150_000_000), bal(mort, 19_000_000), bal(card, 150_000),
            ]);
            // Holdings under balance.
            data.add_holding(inv, HoldingInput { name: "Index".into(), ticker: "VTI".into(), quantity: Quantity::parse("100").unwrap(), value: Money::from_cents(100_000_000), cost: Some(Money::from_cents(90_000_000)), ..Default::default() });
        } else {
            // Negative net worth, card in credit, debt rose (keep Checking > 0 so both books have identical class rows).
            data.upsert_snapshot(d(2026, 10, 1), "", vec![
                bal(chk, 50_000), bal(inv, 1_500_000), bal(mort, 50_000_000), bal(card, -10_000),
            ]);
            data.upsert_snapshot(d(2026, 11, 1), "", vec![
                bal(chk, 20_000), bal(inv, 1_000_000), bal(mort, 55_000_000), bal(card, -25_000),
            ]);
            // Holdings over balance.
            data.add_holding(inv, HoldingInput { name: "Index".into(), ticker: "VTI".into(), quantity: Quantity::parse("100").unwrap(), value: Money::from_cents(2_500_000), cost: Some(Money::from_cents(500_000)), ..Default::default() });
        }

        // Debt projection assumption: paid off quickly vs grows every month.
        if let Some(sc) = data.scenarios.first_mut() {
            sc.assumptions.push(Assumption {
                account: mort,
                annual_rate_bp: if adverse { 1200 } else { 300 },
                monthly: Money::from_cents(if adverse { 50_000 } else { 400_000 }),
            });
        }

        let cats: Vec<_> = data.categories.iter().filter(|c| !c.utility).take(4).map(|c| c.id).collect();
        let (groceries, dining, housing, fourth) = (cats[0], cats[1], cats[2], cats[3]);
        // Same category order, near-equal positive in A vs skewed + net-refund + zero-net in B.
        let [g_amt, d_amt, h_amt] = if !adverse { [70_400, 50_300, 50_200] } else { [900_000, 20_000, 10_000] };
        data.add_bill(BillInput { date: d(2026, 11, 5), category: groceries, amount: Money::from_cents(g_amt), payee: "Market".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        data.add_bill(BillInput { date: d(2026, 11, 6), category: dining, amount: Money::from_cents(d_amt), payee: "Cafe".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        data.add_bill(BillInput { date: d(2026, 11, 7), category: housing, amount: Money::from_cents(h_amt), payee: "Lender".into(), note: String::new(), tags: Vec::new(), debt: Some(mort), splits: Vec::new() });
        data.add_bill(BillInput { date: d(2026, 11, 8), category: fourth, amount: Money::from_cents(if adverse { -15_000 } else { 50_100 }), payee: "Rail".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        // Equal purchase + refund netting to $0 in B vs positive in A (for Month by category grid).
        data.add_bill(BillInput { date: d(2026, 10, 10), category: dining, amount: Money::from_cents(10_000), payee: "Cafe".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        data.add_bill(BillInput { date: d(2026, 10, 11), category: dining, amount: Money::from_cents(if adverse { -10_000 } else { 5_000 }), payee: "Cafe".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        // Prior-year bill for What changed? comparison (opposite-sign #1 change: down in A, up in B).
        data.add_bill(BillInput { date: d(2025, 11, 5), category: groceries, amount: Money::from_cents(if adverse { 60_000 } else { 400_000 }), payee: "Market".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
        // Budget: under limit in A, over limit in B.
        data.budgets.push(BudgetTarget { category: groceries, year: 2026, amount: Some(Money::from_cents(100_000)), cadence: BudgetCadence::Monthly });

        // Pay person: positive take-home in A vs deductions exceeding salary (non-positive) in B.
        let pid = data.add_person("Alex", Frequency::Monthly, Money::from_cents(if adverse { 120_000 } else { 12_000_000 }), d(2026, 1, 1));
        if let Some(p) = data.person_mut(pid) {
            p.lines.push(PayLine { id: crate::model::PayLineId(1), name: "Health".into(), kind: LineKind::BeforeTax, value: PayValue::Amount(Money::from_cents(if adverse { 200_000 } else { 1_000 })) });
        }

        // Income & Pay-linked schedule (changed amount in both, positive vs non-positive in Pay).
        data.add_receipt(ReceiptInput { date: d(2026, 11, 1), amount: Money::from_cents(if adverse { 50_000 } else { 1_000_000 }), source: "Job".into(), note: String::new() });
        data.create_income_schedule(
            ScheduleInput {
                source: "Job".into(),
                amount: Money::from_cents(if adverse { 50_000 } else { 1_000_000 }),
                cadence: Cadence::Monthly { last_day: false },
                first_date: d(2026, 12, 1),
                end_date: None,
                pay_link: Some(PayLink { person: pid, amount: Money::from_cents(500_000), frequency: Frequency::Monthly }),
            },
            demo::today(),
            false,
            false,
        );

        // Goal: reached vs far short.
        data.add_goal(&GoalInput { name: "Reserve".into(), target: Some(Money::from_cents(100_000_000)), by: Some((2030, 6)), accounts: vec![inv] });

        // Life events: covered and paying off nothing vs running short and clearing the debt.
        crate::testutil::add_life_events(&mut data, (chk, if adverse { 90_000_000 } else { 100 }), (mort, if adverse { 500_000_000 } else { 100 }));
        // Retirement: on track vs shortfall.
        data.retire.people.push(Retiree { name: "Alex".into(), born: 1974, retire_age: 52 });
        data.retire.monthly_spend = Money::from_cents(if adverse { 1_200_000 } else { 300_000 });
        data.retire.incomes.push(RetireIncome { id: 1, name: "Pension".into(), monthly: Money::from_cents(100_000), from_age: 65, to_age: None, person: 0, taxed: true });
        crate::model::household::with_milestones(data)
    };
    (build(false), build(true))
}

type FrameSig = Vec<(String, String, Option<[u8; 4]>)>;

fn frame_signature(rt: &Runtime<App>) -> FrameSig {
    let mut out: Vec<_> = rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| {
        let t = e.text?;
        if t.trim().is_empty() { return None; }
        let color = e.text_color.map(|c| [(c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8, (c.a * 255.0).round() as u8]);
        Some((e.key.unwrap_or(e.path), t, color))
    }).collect();
    out.extend(collect_frame_strings(rt).into_iter().filter(|(s, _)| s.starts_with("a11y:")).map(|(s, t)| (s, t, None)));
    fn walk_disabled(n: &rune::rune_json::Value, anc: &str, out: &mut Vec<(String, String, Option<[u8; 4]>)>) {
        let k = n.get("key").and_then(|v| v.as_str()).unwrap_or("node");
        let p = if anc.is_empty() { k.to_owned() } else { format!("{anc}/{k}") };
        if crate::testutil::has_state(n, "disabled") { out.push((format!("a11y-disabled:{p}"), "disabled".into(), None)); }
        if let Some(cs) = n.get("children").and_then(|v| v.as_array()) { for c in cs { walk_disabled(c, &p, out); } }
    }
    walk_disabled(&rt.accessibility_json(), "", &mut out);
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    out
}

#[test]
fn differential_books_produce_identical_text_colors_and_flow_geometry_while_hidden() {
    let (book_a, book_b) = differential_pair();
    let run_views = |data: Data| {
        let mut app = App::scene(data, Route::Overview);
        app.hide_amounts = true;
        let mut rt = boxed_runtime(app);
        rt.frame(0.0);
        frames(&mut rt, 2);

        let mut snapshots: Vec<(&'static str, FrameSig)> = Vec::new();
        let mut capture = |rt: &mut Runtime<App>, label: &'static str| {
            frames(rt, 2);
            snapshots.push((label, frame_signature(rt)));
        };

        capture(&mut rt, "overview");

        let inv_id = rt.state.data.accounts.iter().find(|a| a.name == "Brokerage").unwrap().id;
        let card_id = rt.state.data.accounts.iter().find(|a| a.name == "Visa").unwrap().id;

        rt.update(|s, tx| { s.navigate(Route::NetWorth); s.networth.tab = crate::networth::Tab::Overview; s.land_switch(tx); });
        capture(&mut rt, "networth-overview");

        rt.update(|s, tx| { s.networth.overview_page = Some(crate::networth::OverviewPage::Tier(Tier::Investable)); s.land_switch(tx); });
        capture(&mut rt, "networth-tier-investable");

        rt.update(move |s, _| {
            s.open_choices_direct(card_id, None);
            if let Some(c) = &mut s.networth.choices { c.starts_at = Tier::Liquid; }
        });
        capture(&mut rt, "networth-choices-debt");
        rt.update(|s, _| s.networth.choices = None);

        rt.update(|s, tx| { s.networth.overview_page = None; s.networth.tab = crate::networth::Tab::Accounts; s.land_switch(tx); });
        capture(&mut rt, "networth-accounts");
        rt.update(move |s, tx| { s.open_account(inv_id); s.networth.cost_view = false; s.land_switch(tx); });
        capture(&mut rt, "networth-account-holdings");
        rt.update(|s, tx| { s.networth.cost_view = true; s.land_switch(tx); });
        capture(&mut rt, "networth-account-cost");
        rt.update(|s, tx| { s.networth.account = None; s.networth.tab = crate::networth::Tab::Saved; s.networth.change_open.extend(crate::model::saved_change::ChangePartKind::ALL); s.land_switch(tx); });
        capture(&mut rt, "networth-saved-open");
        rt.update(|s, tx| { s.networth.change_open.clear(); s.networth.tab = crate::networth::Tab::Holdings; s.land_switch(tx); });
        capture(&mut rt, "networth-holdings");
        rt.update(|s, tx| s.show_milestones(s.data.milestones.iter().map(|m| m.id).collect(), tx)); capture(&mut rt, "networth-milestones");
        rt.update(|s, tx| { s.navigate(Route::Expenses); s.set_expenses_view(crate::expenses::View::Spending); s.set_expenses_flow(true); s.land_switch(tx); });
        capture(&mut rt, "expenses-flow");
        let mut flow_ys: Vec<(String, i32)> = rt.elements().into_iter()
            .filter(|e| !e.exiting && e.key.as_deref().is_some_and(|k| k.starts_with("expenses/flow/cat-")))
            .map(|e| (e.key.unwrap(), e.rect[1].round() as i32)).collect();
        flow_ys.sort_by(|a, b| a.0.cmp(&b.0));
        rt.update(|s, tx| { s.set_expenses_flow(false); s.expenses.comparison = crate::expenses::Column::Percent; s.expenses.lower = crate::expenses::Lower::Grid; s.land_switch(tx); });
        capture(&mut rt, "expenses-grid-and-yoy-pct");
        rt.update(|s, tx| { s.expenses.lower = crate::expenses::Lower::Bills; s.set_expenses_view(crate::expenses::View::Budgets); s.land_switch(tx); });
        capture(&mut rt, "expenses-budgets");
        rt.update(|s, tx| { s.set_expenses_view(crate::expenses::View::WhatChanged); s.land_switch(tx); });
        capture(&mut rt, "expenses-what-changed");
        rt.update(|s, tx| {
            let fourth = crate::model::spending_trend::TrendCategory::Category(s.data.categories.iter().filter(|c| !c.utility).nth(3).unwrap().id);
            s.set_expenses_view(crate::expenses::View::Trends);
            (s.expenses.trends.selected_category, s.expenses.trends.selected_month) = (Some(fourth), Some((2026, 11)));
            s.land_switch(tx);
        });
        capture(&mut rt, "expenses-trends");
        rt.update(|s, tx| { s.navigate(Route::CashFlow); s.set_cashflow_view(crate::cashflow::View::Months); s.land_switch(tx); });
        capture(&mut rt, "cashflow-months");
        rt.update(|s, tx| s.open_receipt_form(tx));
        capture(&mut rt, "cashflow-add-income");
        rt.update(|s, _| s.cashflow.form = None);
        rt.update(|s, tx| { s.set_cashflow_view(crate::cashflow::View::Schedules); s.land_switch(tx); });
        capture(&mut rt, "cashflow-schedules");
        rt.update(|s, tx| s.open_new_schedule(tx));
        capture(&mut rt, "cashflow-schedule-new");
        let sc_id = rt.state.data.income_schedules[0].id;
        rt.update(move |s, tx| s.open_edit_schedule(sc_id, tx));
        capture(&mut rt, "cashflow-schedule-edit");
        rt.update(|s, _| s.cashflow.schedule_form = None);
        rt.update(|s, tx| { s.set_cashflow_view(crate::cashflow::View::Next12Months); s.land_switch(tx); });
        capture(&mut rt, "cashflow-ahead");
        rt.update(|s, tx| { s.navigate(Route::Pay); s.land_switch(tx); });
        capture(&mut rt, "pay");
        rt.update(|s, tx| { s.navigate(Route::Projections); s.projections.view = crate::projections::View::Scenarios; s.land_switch(tx); });
        capture(&mut rt, "projections-scenarios");
        rt.update(|s, tx| { s.projections.view = crate::projections::View::Life; s.land_switch(tx); });
        capture(&mut rt, "projections-life");
        rt.update(|s, tx| { s.projections.view = crate::projections::View::Goals; s.land_switch(tx); });
        capture(&mut rt, "projections-goals");
        let gid = rt.state.data.goals[0].id;
        rt.update(move |s, tx| { s.projections.goals.open = Some(gid); s.land_switch(tx); });
        capture(&mut rt, "projections-goal-page");
        rt.update(|s, tx| { s.projections.goals.open = None; s.navigate(Route::Retirement); s.land_switch(tx); });
        capture(&mut rt, "retirement");
        rt.update(|s, _| { s.open_csv_export(None); if let Some(d) = &mut s.csv.dialog { d.snapshots = true; } });
        capture(&mut rt, "csv-snapshots");
        rt.update(|s, _| s.csv.dialog = None);

        (snapshots, flow_ys)
    };

    let (snaps_a, flow_a) = run_views(book_a);
    let (snaps_b, flow_b) = run_views(book_b);

    assert_eq!(flow_a.len(), 4, "expected 4 Flow category rows");
    assert_eq!(flow_a, flow_b, "Flow category y-positions must not encode spending proportions while hidden");

    let mut diffs = Vec::new();
    for ((name, sig_a), (_, sig_b)) in snaps_a.iter().zip(&snaps_b) {
        if sig_a != sig_b {
            let only_a: Vec<_> = sig_a.iter().filter(|x| !sig_b.contains(x)).take(6).collect();
            let only_b: Vec<_> = sig_b.iter().filter(|x| !sig_a.contains(x)).take(6).collect();
            diffs.push(format!("=== {name} ===\n  only in A: {only_a:#?}\n  only in B: {only_b:#?}"));
        }
    }
    assert!(diffs.is_empty(), "Differential privacy leak(s):\n{}", diffs.join("\n"));

    // Overdrawn asset account must not leak "overdrawn", "below zero", or "Assets before debts".
    let mut od = Data::new_file();
    let chk = od.add_account("Checking", C::Cash);
    let inv = od.add_account("Brokerage", C::Investment);
    od.upsert_snapshot(d(2026, 11, 1), "", vec![
        Balance { account: chk, amount: Money::from_cents(-80_000), by: Default::default() },
        Balance { account: inv, amount: Money::from_cents(500_000), by: Default::default() },
    ]);
    let mut app = App::scene(od, Route::NetWorth);
    app.hide_amounts = true;
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    let all_text: Vec<String> = collect_frame_strings(&rt).into_iter().map(|(_, t)| t).collect();
    for bad in ["overdrawn", "below zero", "Assets before debts", "overdraft"] {
        assert!(
            all_text.iter().all(|t| !t.to_ascii_lowercase().contains(&bad.to_ascii_lowercase())),
            "overdrawn account leaked {bad:?} in Net worth Overview"
        );
    }
}

#[test]
fn masked_field_blocks_kill_buffer_handles_paste_and_forward_delete() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.hide_amounts = true;
    let first_bill = app.data.bills[0].id;
    app.open_edit_bill(first_bill);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // 1. No currency symbol drawn beside a masked AmountField.
    let amount_prefix_texts: Vec<String> = rt
        .elements()
        .into_iter()
        .filter(|e| !e.exiting && e.path.contains("expenses%2Fbill%2Famount"))
        .filter_map(|e| e.text)
        .filter(|t| t.contains('$'))
        .collect();
    assert!(amount_prefix_texts.is_empty(), "masked AmountField must not draw currency symbol: {amount_prefix_texts:?}");

    // 2. Native / context-menu paste into a clicked untouched prefilled masked field replaces it.
    rt.update(|s, tx| { if let Some(f) = &mut s.expenses.form { f.amount.edit.set_caret(0); } tx.focus("expenses/bill/amount", false); });
    frames(&mut rt, 2);
    rt.paste("250");
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().amount.edit.text, "250", "paste into untouched masked field must replace");

    // 3. Forward Delete while typing removes one character instead of clearing the whole amount.
    rt.update(|s, _| { if let Some(f) = &mut s.expenses.form { f.amount.edit.set_caret(0); } });
    press(&mut rt, Key::Delete);
    frames(&mut rt, 1);
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().amount.edit.text, "50", "forward Delete should remove one char");

    // 4. Word/line delete shortcuts must NEVER populate Rune's kill buffer for Ctrl+Y yank into a visible field.
    type_text(&mut rt, "9876");
    frames(&mut rt, 1);
    for (key, mods) in [
        (Key::Backspace, Mods::ALT), (Key::Backspace, Mods::CMD),
        (Key::Text("k".into()), Mods::CTRL), (Key::Text("w".into()), Mods::CTRL), (Key::Delete, Mods::ALT),
    ] { rt.key(KeyEvent { key, mods }); }
    frames(&mut rt, 2);
    rt.update(|s, tx| {
        if let Some(f) = &mut s.expenses.form { f.note.edit.text.clear(); f.note.edit.set_caret(0); }
        tx.focus("expenses/bill/note", true);
    });
    frames(&mut rt, 2);
    rt.key(KeyEvent { key: Key::Text("y".into()), mods: Mods::CTRL });
    frames(&mut rt, 2);
    assert_eq!(rt.state.expenses.form.as_ref().unwrap().note.edit.text, "", "yank into Note must not paste masked digits");
}

#[test]
fn enabling_privacy_mode_settles_already_closing_dialog() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    let bill = app.data.bills[0].clone();
    let needle = bill.amount.format_plain();
    app.open_edit_bill(bill.id);
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);

    // Close the dialog so it begins its exit fade (1 frame).
    press(&mut rt, Key::Escape);
    rt.frame(DT);
    assert!(rt.state.expenses.form.is_none());

    // Turn privacy mode on mid-exit: tx.settle() must clear any already-fading dialog text.
    rt.key(KeyEvent { key: Key::Command('h'), mods: Mods::CMD | Mods::SHIFT });
    rt.frame(DT);
    assert!(rt.state.hide_amounts);
    let leaked: Vec<_> = collect_frame_strings(&rt)
        .into_iter()
        .filter(|(_, t)| t.contains(&needle))
        .collect();
    assert!(leaked.is_empty(), "already-closing dialog leaked unmasked text after enabling privacy mode: {leaked:?}");
}

#[test]
fn csv_match_columns_masks_amount_column_even_when_assigned_to_payee() {
    let mut app = App::scene(demo::data(), Route::Expenses);
    app.hide_amounts = true;
    let cat0 = app.data.categories[0].id;
    app.data.import.rules.push(crate::model::csv_import::MerchantRule {
        key: crate::model::payees::key("Nt$18429.75"), payee: "Nt$18429.75".into(), category: cat0,
    });
    app.open_csv_import(false);
    // 4-column CSV with amount-like headers, an unreadable row (triggers RowError.field),
    // and Balance (all currency tags, parenthesized, curly apostrophe, narrow NBSP) mapped to Payee.
    let csv = concat!(
        "Date,Merchant,-18429.75,NZD 18429.75\n",
        "2026-11-01,Fresh Market,-4387.21,NZD (18429.75)\n",
        "2026-11-08,Bad,not-a-number,NT$18429.75\n",
        "2026-11-02,Bakery,12.50,\"18.429,75\"\n",
        "2026-11-03,Shop,-25.00,CHF 18\u{2019}429.75\n",
        "2026-11-04,Cafe,-9.50,\"18\u{202f}429,75 CR\"\n",
        "2026-11-05,Tea,-15.00,NT$18429.75\n",
        "2026-11-06,Kiwi,15.00,CA$18429.75\n",
        "2026-11-07,Kiwi2,15.00,NT$18429.75\n",
    );
    let fid = {
        let p = app.import.picker.as_mut().unwrap();
        let table = crate::model::csv_import::read_csv(csv.as_bytes()).unwrap();
        let detected = crate::model::csv_import::detect_layout_for_file("test.csv", &table);
        let outcome = crate::import::files::ReadFileOutcome {
            path: "test.csv".into(), file_name: "test.csv".into(),
            result: Ok(crate::import::files::ReadCsvFile { table, detected }),
        };
        let id = p.stage_read_outcome(outcome, &app.data, app.today);
        for a in &mut p.accounts { a.kind = crate::model::csv_import::SourceKind::CreditCard; }
        p.files[0].default_kind = crate::model::csv_import::SourceKind::CreditCard;
        (p.files[0].account_status, p.selected) = (crate::import::files::AccountStatus::Chosen, Some(id));
        id
    };
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let check_clean = |rt: &Runtime<App>, stage: &str, expect_mask: bool| {
        let strings = collect_frame_strings(rt);
        for bad in ["4387.21", "18429.75", "18,429", "18.429,75", "18\u{2019}429", "18\u{202f}429"] {
            assert!(strings.iter().all(|(_, t)| !t.contains(bad)), "{stage}: leaked {bad:?}");
        }
        if expect_mask { assert!(strings.iter().any(|(_, t)| t == MASK), "{stage}: expected {MASK}"); }
    };
    // Initial Choose CSV files dialog must mask amount-like headers before Match columns opens.
    assert!(collect_frame_strings(&rt).iter().any(|(_, t)| t.contains("Column 3, Column 4")));
    check_clean(&rt, "picker-initial", false);
    rt.update(move |s, _| {
        s.open_column_mapping(fid, true);
        if let Some(m) = &mut s.import.mapping { (m.date, m.amount_col, m.description, m.category) = (Some(0), Some(2), Some(3), None); }
    });
    frames(&mut rt, 3);
    let map_strings = collect_frame_strings(&rt);
    assert!(map_strings.iter().any(|(_, t)| t.contains("Preview in ")) && map_strings.iter().any(|(_, t)| t.contains(&format!("({MASK})"))));
    check_clean(&rt, "mapping-preview", true);
    // from_change_columns=true returns to Choose CSV files with row-error banner rendered!
    rt.update(|s, tx| s.submit_column_mapping(tx));
    frames(&mut rt, 3);
    let pick_strings = collect_frame_strings(&rt);
    assert!(rt.state.import.picker.is_some() && pick_strings.iter().any(|(_, t)| t.contains(&format!("({MASK})"))));
    check_clean(&rt, "picker-after-mapping", true);
    assert!(collect_frame_strings(&rt).iter().all(|(_, t)| !t.contains("Bill ·") && !t.contains("Refund ·")));
    rt.update(|s, tx| s.continue_csv_picker(tx));
    // Resolve rows (bills, rule-matched refund, skipped) so Post & Row errors dialogs are populated.
    rt.update(|s, _| {
        use crate::model::csv_import::ReviewAction;
        let cat = s.data.categories[0].id;
        let ids: Vec<_> = s.data.import.draft.as_ref().unwrap().rows.iter().map(|r| r.id).collect();
        s.run_import_step(ReviewAction::SetCategory { row: ids[0], category: cat, remember_rule: true });
        s.run_import_step(ReviewAction::SetCategory { row: ids[1], category: cat, remember_rule: false });
        s.run_import_step(ReviewAction::Skip { rows: vec![ids[2]] });
    });
    frames(&mut rt, 3);
    check_clean(&rt, "review-transactions", true);
    let tx_strings = collect_frame_strings(&rt);
    assert!(tx_strings.iter().all(|(_, t)| t != "Refund" && !t.contains("reduces spending")));
    assert_eq!(tx_strings.iter().filter(|(src, t)| !src.starts_with("a11y:") && t == "Rule").count(), 2);
    rt.update(|s, _| s.import.errors_open = true);
    frames(&mut rt, 3);
    check_clean(&rt, "review-row-errors", true);
    rt.update(|s, tx| {
        s.import.errors_open = false;
        s.import.view = crate::import::ImportView::Merchants;
        s.import.detail_open = true;
        s.import.selected = s.data.import.draft.as_ref().and_then(|d| d.rows.first().map(|r| r.id));
        s.land_switch(tx);
    });
    frames(&mut rt, 3);
    check_clean(&rt, "review-merchants", true);
    assert!(collect_frame_strings(&rt).iter().all(|(_, t)| !t.contains("Purchase and refund")));
    rt.update(|s, _| {
        s.import.post_dialog = Some(crate::import::PostDialog {
            show_bills: true, show_refunds: true, show_income: true, show_skipped: true, show_rules: true, error: None,
        });
    });
    frames(&mut rt, 3);
    check_clean(&rt, "review-post-dialog", true);
    let post_strings = collect_frame_strings(&rt);
    assert!(post_strings.iter().any(|(_, t)| t.contains("2 bills")) && post_strings.iter().any(|(_, t)| t.contains("2 refunds")) && post_strings.iter().any(|(_, t)| t.contains("1 skipped")));
}

#[test]
fn non_sheet_dialog_keeps_12pt_field_gap_with_mask_off() {
    let mut app = App::scene(demo::data(), Route::NetWorth);
    app.hide_amounts = false;
    app.open_add_account();
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 3);
    let dialog = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("networth/add-dialog") && !e.exiting).unwrap();
    assert!(dialog.rect[3] <= 482.0, "non-sheet FormDialog height regressed: {}pt", dialog.rect[3]);
}

#[test]
fn pay_quick_fill_clears_amount_on_non_positive_take_home_while_hidden() {
    let (_, mut data) = differential_pair();
    let sam = data.add_person("Sam", Frequency::Monthly, Money::from_cents(6_000_000), d(2026, 1, 1));
    let (alex, sc_id) = (data.pay.people[0].id, data.income_schedules[0].id);
    let mut app = App::scene(data, Route::CashFlow);
    app.hide_amounts = true;
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    // Receipt: Fill from Sam ($5,000+), then Fill from Alex ($0) must clear amount and block saving.
    rt.update(move |s, tx| { s.open_receipt_form(tx); s.fill_receipt_from_pay(sam, tx); s.fill_receipt_from_pay(alex, tx); });
    assert_eq!((rt.state.cashflow.form.as_ref().unwrap().source.edit.text.as_str(), rt.state.cashflow.form.as_ref().unwrap().amount.edit.text.as_str()), ("Alex", ""));
    assert!(rt.state.save_receipt(false, false).is_none(), "must not save Sam's hidden amount under Alex");
    // Schedule: Edit linked schedule, Fill from Alex ($0) must clear amount and block saving.
    rt.update(move |s, tx| {
        s.open_edit_schedule(sc_id, tx);
        s.fill_schedule_from_pay(alex, tx);
        assert!(!s.submit_schedule_form(tx), "must not save stale amount when Pay take-home is non-positive");
    });
    assert_eq!(rt.state.cashflow.schedule_form.as_ref().unwrap().amount.edit.text, "");
}
