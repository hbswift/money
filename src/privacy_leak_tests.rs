//! Privacy-mode leak suite: opens a canary book (with distinctive, recognizable digit strings
//! across every domain) and every registered scene with `hide_amounts = true`, walking every
//! drawn element and every accessibility node (`name`, `description`, `value`).
//!
//! Fails on any currency-formatted amount, any canary digit/quantity string, any mask with a
//! leaking sign/currency/arrow/credit suffix, or any percentage outside the documented
//! allowlist of user-typed rates and fixed reference copy.

use rune::Runtime;
use rune::rune_json::Value;

use crate::app::{App, Route};
use crate::model::budgets::{Cadence as BudgetCadence, Target as BudgetTarget};
use crate::model::expenses::BillInput;
use crate::model::goals::GoalInput;
use crate::model::holdings::{HoldingInput, Metal, Quantity, WeightUnit};
use crate::model::income::ReceiptInput;
use crate::model::pay::{Bonus, Frequency, LineKind, PayLine, Value as PayValue};
use crate::model::retire::{Income as RetireIncome, Retiree};
use crate::model::schedules::{Cadence, ScheduleInput};
use crate::model::{AccountCategory as C, Balance, Data, Date, MASK, Money, demo};
use crate::testutil::{boxed_runtime, frames};

fn date(y: i32, m: u32, d: u32) -> Date {
    Date::new(y, m, d).unwrap_or_else(demo::today)
}

/// A book populated across every feature with recognizable, non-date digit strings so any
/// unmasked amount, quantity, or balance stands out immediately.
pub(super) fn canary_book() -> Data {
    let mut d = Data::new_file();
    let chk = d.add_account("Everyday Checking", C::Cash);
    let sav = d.add_account("High-Yield Savings", C::Cash);
    let inv = d.add_account("Brokerage", C::Investment);
    let mort = d.add_account("Mortgage", C::Mortgage);
    let card = d.add_account("Visa Card", C::CreditCard);
    let over = d.add_account("Amex Overpaid", C::CreditCard);
    if let Some(a) = d.accounts.iter_mut().find(|a| a.id == card) {
        a.credit_limit = Some(Money::from_cents(2_450_000)); // $24,500.00
    }
    if let Some(a) = d.accounts.iter_mut().find(|a| a.id == over) {
        a.credit_limit = Some(Money::from_cents(1_520_000)); // $15,200.00
    }

    // Two snapshots so change, growth, and trend charts all have non-zero deltas.
    let bal = |account, cents| Balance { account, amount: Money::from_cents(cents), by: Default::default() };
    d.upsert_snapshot(date(2026, 10, 1), "Earlier check", vec![
        bal(chk, 68_911_420), bal(sav, 46_102_311), bal(inv, 87_421_988),
        bal(mort, 37_190_412), bal(card, 612_844), bal(over, -42_115),
    ]);
    d.upsert_snapshot(date(2026, 11, 1), "Latest check", vec![
        bal(chk, 71_342_983), bal(sav, 48_261_547), bal(inv, 92_683_119),
        bal(mort, 36_421_855), bal(card, 849_372), bal(over, -63_748),
    ]);

    // Holdings of every kind (stock, coin, metal, other) with distinctive quantities and costs.
    d.add_holding(inv, HoldingInput { name: "Total Market".into(), ticker: "VTI".into(), quantity: Quantity::parse("314.75").unwrap(), value: Money::from_cents(61_940_250), cost: Some(Money::from_cents(51_230_825)), ..Default::default() });
    d.add_holding(inv, HoldingInput { name: "Bitcoin".into(), coin: "BTC".into(), quantity: Quantity::parse("2.8473").unwrap(), value: Money::from_cents(18_764_211), cost: Some(Money::from_cents(14_190_533)), ..Default::default() });
    d.add_holding(inv, HoldingInput { name: "Gold".into(), metal: Some(Metal::Gold), unit: WeightUnit::default(), quantity: Quantity::parse("47.25").unwrap(), value: Money::from_cents(9_841_266), cost: Some(Money::from_cents(8_120_418)), ..Default::default() });
    d.add_holding(inv, HoldingInput { name: "Private Fund".into(), value: Money::from_cents(2_137_392), cost: Some(Money::from_cents(1_988_241)), ..Default::default() });

    // Bills (regular, utility, refund, debt-linked), budgets, and reminders.
    let cat = |d: &Data, name: &str| d.categories.iter().find(|c| c.name == name).map(|c| c.id).unwrap_or_default();
    let (groceries, elec, housing, dining) = (cat(&d, "Groceries"), cat(&d, "Electric"), cat(&d, "Housing"), cat(&d, "Dining"));
    d.add_bill(BillInput { date: date(2026, 11, 5), category: groceries, amount: Money::from_cents(384_729), payee: "Fresh Market".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: date(2026, 11, 8), category: dining, amount: Money::from_cents(192_463), payee: "Bistro".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: date(2026, 11, 9), category: dining, amount: Money::from_cents(-41_892), payee: "Bistro Refund".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: date(2026, 11, 10), category: elec, amount: Money::from_cents(53_917), payee: "City Power".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    d.add_bill(BillInput { date: date(2026, 11, 12), category: housing, amount: Money::from_cents(261_458), payee: "Home Lender".into(), note: String::new(), tags: Vec::new(), debt: Some(mort), splits: Vec::new() });
    d.add_bill(BillInput { date: date(2026, 10, 12), category: groceries, amount: Money::from_cents(74_281), payee: "Fresh Market".into(), note: String::new(), tags: Vec::new(), debt: None, splits: Vec::new() });
    d.budgets.push(BudgetTarget { category: groceries, year: 2026, amount: Some(Money::from_cents(412_500)), cadence: BudgetCadence::Monthly });
    d.budgets.push(BudgetTarget { category: dining, year: 2026, amount: Some(Money::from_cents(168_000)), cadence: BudgetCadence::Monthly });

    // Income receipts and schedule.
    d.add_receipt(ReceiptInput { date: date(2026, 11, 1), amount: Money::from_cents(1_482_764), source: "Employer".into(), note: String::new() });
    d.add_receipt(ReceiptInput { date: date(2026, 10, 15), amount: Money::from_cents(391_628), source: "Consulting".into(), note: String::new() });
    d.create_income_schedule(
        ScheduleInput {
            source: "Employer".into(), amount: Money::from_cents(741_382),
            cadence: Cadence::Monthly { last_day: false }, first_date: date(2026, 12, 1),
            end_date: None, pay_link: None,
        },
        demo::today(), false, false,
    );

    // Goal, Pay person, and Retirement plan.
    d.add_goal(&GoalInput { name: "Coast Goal".into(), target: Some(Money::from_cents(154_321_000)), by: Some((2034, 6)), accounts: vec![inv, sav] });
    crate::testutil::add_life_events(&mut d, (sav, 83_172_645), (mort, 937_461));
    let pid = d.add_person("Alex", Frequency::EveryTwoWeeks, Money::from_cents(19_345_000), date(2026, 1, 1));
    if let Some(p) = d.person_mut(pid) {
        p.lines.push(PayLine { id: crate::model::PayLineId(1), name: "Health".into(), kind: LineKind::BeforeTax, value: PayValue::Amount(Money::from_cents(43_750)) });
        p.bonuses.push(Bonus { id: crate::model::BonusId(1), name: "Annual Bonus".into(), value: PayValue::Amount(Money::from_cents(1_825_000)), withholding_bp: 2200, year: None });
    }
    d.retire.people.push(Retiree { name: "Alex".into(), born: 1986, retire_age: 62 });
    d.retire.monthly_spend = Money::from_cents(864_500);
    d.retire.incomes.push(RetireIncome { id: 1, name: "Pension".into(), monthly: Money::from_cents(328_500), from_age: 65, to_age: None, person: 0, taxed: true });
    d
}

/// Recognizable digit strings from [`canary_book`]: any appearance in drawn or accessibility
/// text while `hide_amounts` is true indicates a leak.
pub(super) const CANARY_TOKENS: &[&str] = &[
    "713,429", "713429", "713.4", "689,114", "689114",
    "482,615", "482615", "461,023", "461023",
    "926,831", "926831", "874,219", "874219",
    "619,402", "512,308", "314.75",
    "187,642", "141,905", "2.8473",
    "98,412", "81,204", "47.25",
    "21,373", "19,882",
    "364,218", "371,904", "8,493", "24,500", "637.48", "15,200", "6,128",
    "3,847", "3847", "1,924", "742.81", "418.92", "539.17", "2,614",
    "4,125", "1,680",
    "14,827", "3,916", "7,413",
    "1,543,210", "1.54M", "831,726", "831726", "9,374", "9374",
    "193,450", "437.50", "18,250",
    "8,645", "3,285",
];

/// Collects every visible or exiting drawn text string and every accessibility `name`,
/// `description`, and `value` from the current frame.
pub(super) fn collect_frame_strings(rt: &Runtime<App>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for el in rt.elements() {
        if let Some(t) = el.text
            && !t.trim().is_empty()
        {
            let tag = el.key.unwrap_or(el.path);
            let state = if el.exiting { "exiting:" } else { "" };
            out.push((format!("el:{state}{tag}"), t));
        }
    }
    fn walk_a11y(node: &Value, anc: &str, out: &mut Vec<(String, String)>) {
        let own = node.get("key").and_then(Value::as_str);
        let role = node.get("role").and_then(Value::as_str).unwrap_or("node");
        let path = match own {
            Some(k) if anc.is_empty() => k.to_owned(),
            Some(k) => format!("{anc}/{k}"),
            None if anc.is_empty() => role.to_owned(),
            None => format!("{anc}/{role}"),
        };
        for field in ["name", "description", "value"] {
            if let Some(s) = node.get(field).and_then(Value::as_str)
                && !s.trim().is_empty()
            {
                out.push((format!("a11y:{path}.{field}"), s.to_owned()));
            }
        }
        if let Some(children) = node.get("children").and_then(Value::as_array) {
            for c in children {
                walk_a11y(c, &path, out);
            }
        }
    }
    walk_a11y(&rt.accessibility_json(), "", &mut out);
    out
}

/// Checks whether a string contains a currency symbol adjacent to a digit.
fn has_currency_amount(s: &str) -> Option<&'static str> {
    const SYMBOLS: &[&str] = &["$", "\u{20ac}", "\u{00a3}", "\u{00a5}", "\u{20b9}", "CHF ", "kr "];
    for sym in SYMBOLS {
        let mut rest = s;
        while let Some(pos) = rest.find(sym) {
            let after = &rest[pos + sym.len()..];
            let first = after.trim_start_matches([' ', '\u{00a0}', '+', '-', '\u{2212}']).chars().next();
            if first.is_some_and(|c| c.is_ascii_digit()) {
                return Some(sym);
            }
            rest = after;
        }
    }
    None
}

/// Checks whether a masked string leaks a sign, currency symbol, arrow, or credit-card polarity.
fn has_mask_decorator(s: &str) -> Option<&'static str> {
    const BAD: &[&str] = &[
        "+••••••", "-••••••", "\u{2212}••••••", "$••••••", "\u{20ac}••••••", "\u{00a3}••••••",
        "\u{2191}••••••", "\u{2193}••••••", "••••••%",
    ];
    if let Some(pat) = BAD.iter().copied().find(|pat| s.contains(pat)) {
        return Some(pat);
    }
    // Overpaid credit cards must never show "•••••• credit", whereas Pay's tax explanation
    // legitimately masks a personal tax credit as "deducted, •••••• credit".
    if s.contains("•••••• credit") && !s.contains("deducted, •••••• credit") {
        return Some("•••••• credit");
    }
    None
}

/// Finds any `<digits>%` token in `s` that is not in the documented allowlist of user-typed
/// rates or fixed reference copy.
///
/// Documented exceptions:
/// 1. User-typed setting rates: growth / return / interest / inflation / raise / tax /
///    withholding / bonus / Roth / fixed asset-class split / safe withdrawal ("4% rule") /
///    Pay 5-year raise cells (`pay/year-*/raise`) / Invest return-rate headers (`At 10%`).
/// 2. Static validation-range messages ("Enter a share above 0% and below 100%.",
///    "Enter a rate between −50% and 50%.").
/// 3. Tax-table statutory references ("22%", "6.2%", etc.) and Pay's rate phrases.
/// 4. Non-financial UI progress percentages (update download progress, e.g. "42%" on Updates).
/// 5. Widget gallery (`widgets*`) static demo copy, which does not represent book figures.
fn disallowed_percent(source: &str, text: &str, scene: &str) -> Option<String> {
    if scene.starts_with("widgets") || source.contains("updates/") || text.starts_with("Downloading update (") {
        return None;
    }
    if source.contains("settings/version/") && text.contains(" MB") {
        return None;
    }
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'%' || i == 0 {
            continue;
        }
        let mut start = i;
        while start > 0 && (bytes[start - 1].is_ascii_digit() || bytes[start - 1] == b'.') {
            start -= 1;
        }
        if start == i || !bytes[i - 1].is_ascii_digit() {
            continue;
        }
        let token = &text[start..=i];
        if allowed_percent_context(source, text, token) {
            continue;
        }
        return Some(token.to_owned());
    }
    None
}

fn allowed_percent_context(source: &str, text: &str, token: &str) -> bool {
    let low = text.to_ascii_lowercase();
    let src = source.replace("%2F", "/").to_ascii_lowercase();
    // 1. User-typed setting controls and rate-only tables (never derived balance/spending shares).
    let setting_source = [
        "projections/rate-", "projections/inflation", "projections/horizon", "projections/invest/table",
        "pay/rate", "pay/line", "pay/bonus", "pay/raise", "pay/tax", "pay/person", "pay/withholding", "/raise",
        "networth/overview/reconcile-", "networth/overview/class-split", "networth/choices/split-preview",
        "retirement/in/growth", "retirement/in/inflation", "retirement/in/tax", "retirement/assumptions",
    ];
    if setting_source.iter().any(|p| src.contains(p)) {
        return true;
    }
    // 2. Static validation-range messages and fixed reference copy (never derived from user amounts).
    let exact_or_fixed = [
        "enter a share above 0% and below 100%.", "enter a rate between \u{2212}50% and 50%.",
        "the 4% rule", "4% rule", "rule of 72", "inflation", "today\u{2019}s money", "today's money",
        "grows at ", "grow at ", "grows by ", "each year", "of salary", "of pay", "of taxable",
        "taxed as income", "taxed on gains", "tax rate", "state tax", "withholding",
        "social security", "medicare", "target split", "fixed split", "target mix", "class split",
        "loses ", "per year", "/yr", "apr", "apy", "yield", "yearly growth", "yearly interest",
        "expected return", "annual raise", "default growth", "default interest",
        "after retirement everything grows",
    ];
    if exact_or_fixed.iter().any(|p| low.contains(p)) {
        return true;
    }
    // 3. Explicit user-typed fixed asset-class split summaries ("Stocks 70% · Bonds 30%").
    if src.contains("split") || (low.contains('\u{b7}') && (low.contains("stocks ") || low.contains("bonds "))) {
        return true;
    }
    // 4. Standalone typed rate cells/inputs (e.g. "7.0%", "2.5%", "15%") keyed as a rate setting.
    if text.trim() == token && (src.contains("rate") || src.contains("inflation") || src.contains("tax") || src.contains("raise") || src.contains("split") || src.contains("growth") || src.contains("interest")) {
        return true;
    }
    false
}

/// Collects any leaks in the current frame without panicking.
pub(super) fn find_leaks(where_: &str, rt: &Runtime<App>, canary_tokens: &[&str]) -> Vec<String> {
    let mut violations = Vec::new();
    for (source, text) in collect_frame_strings(rt) {
        if where_.starts_with("widgets") {
            continue;
        }
        if let Some(sym) = has_currency_amount(&text) {
            let statutory = text.contains("Social Security") && text.contains("wage")
                || text.contains("standard deduction")
                || text.contains("2026 federal")
                || text.contains("2025 federal")
                || text.contains("Example:")
                || text.contains("e.g.");
            if !statutory {
                violations.push(format!("[currency {sym}] {source} = {text:?}"));
            }
        }
        for tok in canary_tokens {
            if text.contains(tok) {
                violations.push(format!("[canary {tok}] {source} = {text:?}"));
            }
        }
        if let Some(bad) = has_mask_decorator(&text) {
            violations.push(format!("[mask-decorator {bad}] {source} = {text:?}"));
        }
        if let Some(pct) = disallowed_percent(&source, &text, where_) {
            violations.push(format!("[percent {pct}] {source} = {text:?}"));
        }
    }
    violations
}

/// Asserts that the current rendered frame leaks no amounts, canary tokens, decorated masks,
/// or derived percentages.
pub(super) fn assert_no_leaks(where_: &str, rt: &Runtime<App>, canary_tokens: &[&str]) {
    let violations = find_leaks(where_, rt, canary_tokens);
    assert!(
        violations.is_empty(),
        "Privacy leak detected in {where_} ({} violation(s)):\n{}",
        violations.len(),
        violations.join("\n")
    );
}

#[test]
fn canary_book_has_no_leaks_on_any_screen_tab_or_dialog() {
    let mut app = App::scene(canary_book(), Route::Overview);
    app.hide_amounts = true;
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);

    // 1. Overview (and verify the mask string is actually rendered!).
    assert_no_leaks("canary/overview", &rt, CANARY_TOKENS);
    assert!(
        collect_frame_strings(&rt).iter().any(|(_, t)| t.contains(MASK)),
        "expected masked figures ({MASK}) on Overview"
    );

    // 2. Book switcher open.
    rt.update(|s, _| s.books.switcher_open = true);
    frames(&mut rt, 2);
    assert_no_leaks("canary/book-switcher", &rt, CANARY_TOKENS);
    rt.update(|s, _| s.books.switcher_open = false);
    frames(&mut rt, 1);

    // 3. Net worth: all tabs + Update balances + Add account + Add holding.
    rt.update(|s, tx| { s.navigate(Route::NetWorth); s.land_switch(tx); });
    frames(&mut rt, 2);
    for (name, tab) in [
        ("overview", crate::networth::Tab::Overview),
        ("accounts", crate::networth::Tab::Accounts),
        ("snapshots", crate::networth::Tab::Snapshots),
        ("saved", crate::networth::Tab::Saved),
        ("holdings", crate::networth::Tab::Holdings),
    ] {
        rt.update(move |s, tx| { s.networth.tab = tab; s.land_switch(tx); });
        frames(&mut rt, 2);
        assert_no_leaks(&format!("canary/networth/{name}"), &rt, CANARY_TOKENS);
    }
    // Net worth tier detail and Saved vs grew expanded breakdown.
    rt.update(|s, tx| {
        s.networth.tab = crate::networth::Tab::Overview;
        s.networth.overview_page = Some(crate::networth::OverviewPage::Tier(crate::model::tiers::Tier::Liquid));
        s.land_switch(tx);
    });
    frames(&mut rt, 2);
    assert_no_leaks("canary/networth/tier-liquid", &rt, CANARY_TOKENS);
    rt.update(|s, tx| {
        s.networth.overview_page = None;
        s.networth.tab = crate::networth::Tab::Saved;
        s.networth.change_open.extend(crate::model::saved_change::ChangePartKind::ALL);
        s.land_switch(tx);
    });
    frames(&mut rt, 2);
    assert_no_leaks("canary/networth/saved-expanded", &rt, CANARY_TOKENS);
    rt.update(|s, _| s.networth.change_open.clear());
    rt.update(|s, _| s.open_update_balances(None));
    frames(&mut rt, 2);
    assert_no_leaks("canary/networth/update-dialog", &rt, CANARY_TOKENS);
    rt.update(|s, _| s.networth.update = None);
    frames(&mut rt, 2);
    let first_h = rt.state.data.holdings.first().unwrap().id;
    rt.update(move |s, tx| s.open_edit_holding(first_h, tx));
    frames(&mut rt, 2);
    assert_no_leaks("canary/networth/edit-holding-dialog", &rt, CANARY_TOKENS);
    rt.update(|s, _| s.networth.holding = None);
    frames(&mut rt, 2);

    // 4. Expenses: all 5 views + Edit bill.
    rt.update(|s, tx| { s.navigate(Route::Expenses); s.land_switch(tx); });
    frames(&mut rt, 2);
    for (name, view) in [
        ("spending", crate::expenses::View::Spending),
        ("budgets", crate::expenses::View::Budgets),
        ("recurring", crate::expenses::View::Recurring),
        ("what-changed", crate::expenses::View::WhatChanged),
        ("trends", crate::expenses::View::Trends),
    ] {
        rt.update(move |s, tx| { s.set_expenses_view(view); s.land_switch(tx); });
        frames(&mut rt, 2);
        assert_no_leaks(&format!("canary/expenses/{name}"), &rt, CANARY_TOKENS);
    }
    rt.update(|s, tx| { s.set_expenses_view(crate::expenses::View::Spending); s.set_expenses_flow(true); s.land_switch(tx); });
    frames(&mut rt, 2);
    assert_no_leaks("canary/expenses/flow", &rt, CANARY_TOKENS);
    rt.update(|s, _| s.set_expenses_flow(false));
    let first_bill = rt.state.data.bills.first().unwrap().id;
    rt.update(move |s, _| s.open_edit_bill(first_bill));
    frames(&mut rt, 2);
    assert_no_leaks("canary/expenses/edit-bill-dialog", &rt, CANARY_TOKENS);
    rt.update(|s, _| s.cancel_bill_form());
    frames(&mut rt, 2);

    // 5. Cash flow: all 5 views + Edit income.
    rt.update(|s, tx| { s.navigate(Route::CashFlow); s.land_switch(tx); });
    frames(&mut rt, 2);
    for (name, view) in [
        ("months", crate::cashflow::View::Months),
        ("income", crate::cashflow::View::Income),
        ("schedules", crate::cashflow::View::Schedules),
        ("calendar", crate::cashflow::View::Calendar),
        ("next-12", crate::cashflow::View::Next12Months),
    ] {
        rt.update(move |s, tx| { s.set_cashflow_view(view); s.land_switch(tx); });
        frames(&mut rt, 2);
        assert_no_leaks(&format!("canary/cashflow/{name}"), &rt, CANARY_TOKENS);
    }
    let first_rcpt = rt.state.data.receipts.first().unwrap().id;
    rt.update(move |s, tx| s.open_edit_receipt(first_rcpt, tx));
    frames(&mut rt, 2);
    assert_no_leaks("canary/cashflow/edit-receipt-dialog", &rt, CANARY_TOKENS);
    rt.update(|s, _| s.cashflow.form = None);
    frames(&mut rt, 2);

    // 6. Projections: Forecast + Life events + Saved forecasts + Goals + Edit goal.
    rt.update(|s, tx| { crate::testutil::add_saved_forecast(s); s.navigate(Route::Projections); s.land_switch(tx); });
    frames(&mut rt, 2);
    assert_no_leaks("canary/projections/forecast", &rt, CANARY_TOKENS);
    for (name, view) in [("life-events", crate::projections::View::Life), ("saved", crate::projections::View::Saved), ("goals", crate::projections::View::Goals)] {
        rt.update(move |s, tx| { s.projections.view = view; s.land_switch(tx); });
        frames(&mut rt, 2);
        assert_no_leaks(&format!("canary/projections/{name}"), &rt, CANARY_TOKENS);
    }
    let first_goal = rt.state.data.goals.first().unwrap().id;
    rt.update(move |s, tx| { s.projections.goals.open = Some(first_goal); s.land_switch(tx); });
    frames(&mut rt, 2);
    assert_no_leaks("canary/projections/goal-page", &rt, CANARY_TOKENS);
    rt.update(|s, tx| { s.projections.goals.open = None; s.land_switch(tx); });
    rt.update(move |s, _| s.open_goal_form(Some(first_goal)));
    frames(&mut rt, 2);
    assert_no_leaks("canary/projections/edit-goal-dialog", &rt, CANARY_TOKENS);
    rt.update(|s, _| s.projections.goals.form = None);
    frames(&mut rt, 2);

    // 7. Pay, Retirement, Settings + CSV Export (Bills & Snapshots).
    for (name, route) in [("pay", Route::Pay), ("retirement", Route::Retirement), ("settings", Route::Settings)] {
        rt.update(move |s, tx| { s.navigate(route); s.land_switch(tx); });
        frames(&mut rt, 2);
        assert_no_leaks(&format!("canary/{name}"), &rt, CANARY_TOKENS);
    }
    rt.update(|s, _| s.open_csv_export(None));
    frames(&mut rt, 2);
    assert_no_leaks("canary/csv-bills", &rt, CANARY_TOKENS);
    rt.update(|s, _| if let Some(d) = &mut s.csv.dialog { d.snapshots = true; });
    frames(&mut rt, 2);
    assert_no_leaks("canary/csv-snapshots", &rt, CANARY_TOKENS);
}

#[test]
fn leak_detector_fails_when_amounts_are_unmasked() {
    let mut app = App::scene(canary_book(), Route::Overview);
    app.hide_amounts = false;
    let mut rt = boxed_runtime(app);
    rt.frame(0.0);
    frames(&mut rt, 2);
    let leaks = find_leaks("unmasked-canary", &rt, CANARY_TOKENS);
    assert!(!leaks.is_empty(), "leak detector must report leaks when privacy mode is off");
}

#[test]
fn every_registered_scene_has_no_leaks_with_privacy_mode_on() {
    // Reuse one headless runtime so InterVariable and the renderer initialize once.
    let mut rt = boxed_runtime(App::scene(Data::new_file(), crate::shell::first_route()));
    rt.frame(0.0);
    let mut all_failures = Vec::new();
    for &(name, setup) in &crate::scenes() {
        if name.starts_with("widgets") {
            continue;
        }
        let mut app = App::scene(Data::new_file(), crate::shell::first_route());
        setup(&mut app);
        app.hide_amounts = true;
        rt.update(move |s, tx| {
            *s = app;
            s.land_switch(tx);
        });
        frames(&mut rt, 2);
        let leaks = find_leaks(name, &rt, &[]);
        if !leaks.is_empty() {
            all_failures.push(format!("=== {name} ({}) ===\n{}", leaks.len(), leaks.join("\n")));
        }
    }
    assert!(
        all_failures.is_empty(),
        "Privacy leaks across {} scene(s):\n{}",
        all_failures.len(),
        all_failures.join("\n")
    );
}
