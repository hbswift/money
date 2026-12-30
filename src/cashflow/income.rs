//! Cash flow's Income view (20, 81, 90, 91, 92, 120) and the page with no income recorded (22).

use rune::{Align, Cx, El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, Select, SelectOption};

use super::months::note;
use crate::app::App;
use crate::model::expenses::Period;
use crate::model::income::{Flow, Receipt};
use crate::model::loans::Gap;
use crate::model::payees;
use crate::model::periods::Choice;
use crate::ui::{EmptyState, Layout, MoneyText, chip, icons, theme};

/// A source's decorative colour: a stable slot by first use (Alex blue, Sam teal). `order` is
/// the sources' keys, first used first (see `page`).
pub(super) fn source_ink(order: &[String], k: &Kit, source: &str) -> rune::Color {
    let key = payees::key(source);
    let i = order.iter().position(|x| *x == key).unwrap_or(0);
    [theme::blue(k), theme::teal(k), theme::violet(k), theme::amber(k)][i % 4]
}

/// Source initial disc shared by Income and Schedules.
pub(super) fn badge(k: &Kit, ink: rune::Color, label: &str) -> El {
    let initial = label.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    row().size(24.0, 24.0).radius(12.0).center().fill(ink.alpha(0.12)).a11y_hidden()
        .child(text(initial).font(k.ty.small_medium).color(ink))
}

/// Cached `(normalized_key, display_spelling)` per receipt source, most recent first.
pub(super) fn cached_sources(s: &App) -> std::rc::Rc<Vec<(String, String)>> {
    s.cashflow.sources_cache.get_or_compute(s.data_revision, || s.data.receipt_sources_keyed())
}

/// Stable first-use order of all source keys across receipts and schedules.
pub(super) fn source_order(s: &App) -> Vec<String> {
    source_order_from(s, &cached_sources(s))
}

fn source_order_from(s: &App, sources: &[(String, String)]) -> Vec<String> {
    let mut order: Vec<String> = sources.iter().rev().map(|(k, _)| k.clone()).collect();
    for sc in &s.data.income_schedules {
        let key = payees::key(&sc.source);
        if !key.is_empty() && !order.contains(&key) {
            order.push(key);
        }
    }
    order
}

/// Neutral `From schedule` chip shown beside a generated receipt's source (windows 90–95).
pub(super) fn status_chip(k: &Kit, label: &str) -> El {
    chip::chip(k, label)
}

/// The Income list's row height and its date and amount columns.
fn dims(compact: bool) -> (f32, f32, f32) {
    if compact { (48.0, 112.0, 114.0) } else { (43.0, 146.0, 125.0) }
}

/// One receipt's row on the Income list.
fn receipt_row(s: &App, k: &Kit, order: &[String], r: &Receipt, compact: bool) -> El {
    let (row_h, date_w, amount_w) = dims(compact);
    let id = r.id;
    let ink = source_ink(order, k, r.source_label());
    let note_text = if r.note.is_empty() { "\u{2014}".to_owned() } else { r.note.clone() };
    let from_schedule = r.scheduled_origin.is_some();

    // Source name truncates first so the `From schedule` chip never disappears.
    let mut name_row = row().min_w(0.0).gap(8.0).items_center()
        .child(text(r.source_label().to_owned()).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate().shrink().min_w(0.0));
    if from_schedule {
        name_row = name_row.child(status_chip(k, "From schedule"));
    }
    let mut source = col().grow(1.0).w(0.0).min_w(0.0).child(name_row);
    if compact {
        source = source.child(text(note_text.clone()).font(k.ty.small).color(k.c.text_muted).single_line().truncate());
    }
    let spoken = if from_schedule {
        format!("Edit {} income from {}, {}, from schedule", r.source_label(), r.date.short(), r.amount.format(s.symbol()))
    } else {
        format!("Edit {} income from {}, {}", r.source_label(), r.date.short(), r.amount.format(s.symbol()))
    };
    let mut line = row().key(format!("cashflow/receipt-{id}")).w_full().h(row_h).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer).hover_fill(k.c.hover).press_fill(k.c.pressed)
        .label(spoken)
        .on_press(move |s: &mut App, tx: &mut Tx| s.open_edit_receipt(id, tx))
        .child(row().w(date_w).child(text(r.date.short()).font(k.ty.ui).color(k.c.text_muted)))
        .child(row().grow(1.0).w(0.0).min_w(0.0).gap(8.0).items_center().pr(8.0).child(badge(k, ink, r.source_label())).child(source));
    if !compact {
        line = line.child(row().grow(1.28).w(0.0).min_w(0.0).child(text(note_text).font(k.ty.ui).color(k.c.text_muted).single_line().truncate()));
    }
    line = line.child(row().w(amount_w).justify_end().child(MoneyText::new(r.amount, s.symbol()).style(theme::tabular(k.ty.ui_medium)).build(k)))
        .child(row().w(if compact { 20.0 } else { 24.0 }).justify_end().child(icon(&icons::CHEVRON_RIGHT, 12.0).color(k.c.icon_muted)));
    // Inside the list's scroll: the ring is drawn within the row.
    k.focus_ring(crate::ui::describe_row(line), 2.0, -2.0)
}

/// The Date header: newest or oldest first (B2, Entry and editing 1).
fn sort_date(s: &App, k: &Kit) -> El {
    let oldest = s.cashflow.oldest_first;
    let r = row().key("cashflow/receipts/sort").gap(4.0).items_center().radius(4.0).pr(4.0)
        .role("button").focusable(true).press_on_return().cursor(rune::Cursor::Pointer)
        .label("Sort income by date").append_control_description(if oldest { "Oldest first" } else { "Newest first" })
        .on_press(|s: &mut App, _: &mut Tx| s.cashflow.oldest_first = !s.cashflow.oldest_first)
        .child(text("Date").font(k.ty.small).color(k.c.text_muted).single_line())
        .child(icon(if oldest { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN }, 12.0).color(k.c.icon_muted));
    k.interactive(r)
}

/// Batch review mode (window 91): only surviving ids from this batch, ignoring period/source.
fn review_page(s: &App, cx: &Cx<App>, k: &Kit, ids: &[crate::model::ReceiptId], layout: Layout, compact: bool) -> Vec<El> {
    let mut shown: Vec<&Receipt> = ids.iter().filter_map(|id| s.data.receipt(*id)).collect();
    if s.cashflow.oldest_first {
        shown.sort_by(|a, b| a.date.cmp(&b.date).then(b.id.cmp(&a.id)));
    } else {
        shown.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
    }
    let done_btn = Button::new("Done")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .on_press(crate::instant::switching(|s: &mut App, _: &mut Tx| s.end_recorded_review(None)))
        .build(k)
        .key("cashflow/review/done");
    let banner = crate::ui::Banner::Info.row(k, compact).key("cashflow/review/banner").flex_wrap()
        .child(icon(&icons::INFO, 16.0).color(k.c.icon_muted).a11y_hidden())
        .child(
            text("Check these payments against what arrived. Open a row to correct or delete it.")
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap()
                .grow(1.0)
                .w(0.0)
                .min_w(180.0),
        )
        .child(done_btn);

    let count = if shown.len() == 1 { "1 entry".to_owned() } else { format!("{} entries", shown.len()) };
    let chip_el = chip::Chip::new("Just recorded")
        .on_remove("cashflow/review/chip/remove", crate::instant::switching(|s: &mut App, _: &mut Tx| s.end_recorded_review(None)))
        .build(k)
        .key("cashflow/review/chip")
        .label("Just recorded");
    let head = row().w_full().min_h(28.0).gap(12.0).items_center()
        .child(text("Income received").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(text(count).font(k.ty.ui).color(k.c.text_muted))
        .child(el().grow(1.0))
        .child(chip_el);

    let visible = rows(cx, layout, compact, "cashflow/receipts", if compact { 5 } else { 9 });
    let list = receipts_table(s, k, &shown, &source_order(s), compact, visible);
    vec![banner, col().w_full().gap(12.0).child(head).child(list)]
}

/// How many receipts show before the list scrolls, with `last` at the end of the page.
fn rows(cx: &Cx<App>, layout: Layout, compact: bool, last: &str, least: usize) -> usize {
    layout.rows(cx, ["cashflow/page", "cashflow/receipts-scroll", last], 0.0, dims(compact).0, least)
}

fn receipts_table(s: &App, k: &Kit, shown: &[&Receipt], order: &[String], compact: bool, visible: usize) -> El {
    let mut list = col().key("cashflow/receipts").w_full().role("table").label("Income received");
    let small = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
    let (row_h, date_w, amount_w) = dims(compact);
    let mut header = row().w_full().h(32.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .child(row().w(date_w).child(sort_date(s, k))).child(row().grow(1.0).w(0.0).child(small("Source")));
    if !compact {
        header = header.child(row().grow(1.28).w(0.0).child(small("Note")));
    }
    list = list.child(header.child(row().w(amount_w).justify_end().child(small("Amount"))).child(el().w(if compact { 20.0 } else { 24.0 })));
    let pos: std::collections::HashMap<crate::model::ReceiptId, usize> =
        s.data.receipts.iter().enumerate().map(|(i, r)| (r.id, i)).collect();
    let indices: std::rc::Rc<Vec<usize>> =
        std::rc::Rc::new(shown.iter().filter_map(|r| pos.get(&r.id).copied()).collect());
    let (keys, kit, order) = (indices.clone(), k.clone(), std::rc::Rc::new(order.to_vec()));
    let rows = col().key("cashflow/receipts-rows").w_full().growth(rune::GrowthSpec::default()).virtual_rows(indices.len(), row_h,
        move |s: &App, i| keys.get(i).and_then(|&j| s.data.receipts.get(j)).map_or_else(|| format!("cashflow/receipt-row-{i}"), |r| format!("cashflow/receipt-{}", r.id)).into(),
        move |s: &App, i| match indices.get(i).and_then(|&j| s.data.receipts.get(j)) {
            Some(r) => receipt_row(s, &kit, &order, r, compact),
            None => el().h(row_h),
        });
    list.child(k.scroll_bar(
        col()
            .key("cashflow/receipts-scroll")
            .w_full()
            .h(row_h * shown.len().min(visible) as f32)
            .scroll(rune::ScrollSpec::default())
            .child(rows),
    ))
}

pub fn page(s: &App, cx: &Cx<App>, k: &Kit, layer: &mut Vec<El>, layout: Layout, compact: bool) -> Vec<El> {
    if let Some(batch) = &s.cashflow.review_batch {
        return review_page(s, cx, k, batch, layout, compact);
    }
    let span = s.cashflow_span();
    if span.from > s.today {
        return vec![super::months::future(k)];
    }
    let mut out: Vec<El> = Vec::new();
    if let Some(msg) = &s.cashflow.review_empty_status {
        out.push(
            row().key("cashflow/review/empty-status").w_full().gap(8.0).items_center().role("status")
                .child(text(msg.clone()).font(k.ty.ui).color(k.c.text_muted))
                .child(crate::ui::buttons::section_action("Dismiss")
                    .on_press(|s: &mut App, _: &mut Tx| s.cashflow.review_empty_status = None)
                    .build(k).key("cashflow/review/empty-dismiss")),
        );
    }
    let all = s.data.receipts_in(span);
    // A month's drill: its dates as a removable chip (B2 workflow 2).
    if let Some(d) = &s.cashflow.drill {
        let dates = crate::model::periods::range_words(d.span);
        out.push(row().key("cashflow/drill").w_full().gap(12.0).items_center()
            .child(chip::Chip::new(dates.clone()).max_width(260.0)
                .on_remove("cashflow/drill-dates/remove", |s: &mut App, _: &mut Tx| s.end_income_drill())
                .build(k).key("cashflow/drill-dates").label(dates)));
    }
    // No receipt in the chosen dates (whatever the source filter): 22 / 120, as By month says.
    if all.is_empty() {
        let f = s.data.flow(span);
        out.extend(no_income(s, k, span, &f, &s.data.loan_gaps(span, s.today)));
        return out;
    }
    let recent = s.data.recent_receipts();
    if !recent.is_empty() {
        let mut buttons = row().w_full().gap(12.0).flex_wrap();
        for r in &recent {
            let (source, amount, note, date) = (r.source.clone(), r.amount, r.note.clone(), r.date);
            let same_label = recent.iter().any(|other| {
                r.id != other.id && r.source_label() == other.source_label() && r.amount == other.amount
            });
            let mut spoken = format!("Use {} income of {} from {}", r.source_label(), amount.format(s.symbol()), date.short());
            let description = if note.is_empty() { "No note".to_owned() } else { format!("Note \u{201c}{note}\u{201d}") };
            if same_label { spoken.push_str(&format!(", {description}")); }
            let label = format!("{}  \u{b7}  {}", r.source_label(), r.amount.format(s.symbol()));
            let button = Button::new(label).variant(ButtonVariant::Neutral).icon(&icons::PLUS)
                .disabled(crate::ui::edits::locked())
                .on_press(move |s: &mut App, tx: &mut Tx| s.open_receipt_from(&source, amount, &note, date, tx))
                .build(k).label(spoken).key(format!("cashflow/recent-{}", r.id));
            buttons = buttons.child(if same_label {
                row().w_full().items_center().gap(12.0)
                    .child(button.max_w(290.0))
                    .child(text(description).font(k.ty.ui).color(k.c.text_base).wrap().grow(1.0).min_w(0.0).a11y_hidden())
            } else { button });
        }
        out.push(col().w_full().gap(12.0)
            .child(row().w_full().gap(12.0).items_center()
                .child(text("Use a recent entry").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading").grow(1.0))
                .child(text("Opens with today\u{2019}s date").font(k.ty.small).color(k.c.text_muted)))
            .child(buttons));
    }
    // The source filter.
    let key = s.cashflow.source.clone();
    let mut shown: Vec<&Receipt> = all.iter().copied().filter(|r| key.as_ref().is_none_or(|k| payees::key(r.source_label()) == *k)).collect();
    if s.cashflow.oldest_first {
        shown.sort_by(|a, b| a.date.cmp(&b.date).then(b.id.cmp(&a.id)));
    }
    let keyed_sources = cached_sources(s);
    let order = source_order_from(s, &keyed_sources);
    let mut sources: Vec<SelectOption> = vec![SelectOption::new("all", "All sources")];
    for (src_key, src) in keyed_sources.iter() {
        sources.push(SelectOption::new(format!("src:{src_key}"), src.clone()));
    }
    let current = key.as_ref().map_or_else(|| "all".into(), |k| format!("src:{k}"));
    let mut quiet = k.clone();
    quiet.c.text_base = k.c.text_muted;
    let filter = Select::options("cashflow/source", &sources).label("Income source").current(Some(&current))
        .open_state(&s.cashflow.source_menu, |s: &mut App| &mut s.cashflow.source_menu)
        .on_choose(|s: &mut App, id: &str, _: &mut Tx| s.cashflow.source = id.strip_prefix("src:").map(str::to_owned))
        .build(&quiet, layer).mr(-4.0);
    let count = if shown.len() == 1 { "1 entry".to_owned() } else { format!("{} entries", shown.len()) };
    let head = row().w_full().min_h(28.0).gap(12.0).items_center()
        .child(text("Income received").font(theme::SECTION_TITLE).color(k.c.text_base).role("heading"))
        .child(text(count).font(k.ty.ui).color(k.c.text_muted))
        .child(el().grow(1.0)).child(filter);

    let has_notice = s.cashflow.recorded_notice.as_ref().is_some_and(|n| !n.is_empty(&s.data));
    let least = if compact { if has_notice { 4 } else { 5 } } else if has_notice { 8 } else { 9 };
    let visible = rows(cx, layout, compact, "cashflow/income-note", least);
    let list = if shown.is_empty() {
        let small = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line();
        let (_, date_w, amount_w) = dims(compact);
        let mut header = row().w_full().h(32.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(row().w(date_w).child(sort_date(s, k))).child(row().grow(1.0).w(0.0).child(small("Source")));
        if !compact {
            header = header.child(row().grow(1.28).w(0.0).child(small("Note")));
        }
        let words = match key.as_ref().and_then(|k| keyed_sources.iter().find(|(sk, _)| sk == k).map(|(_, n)| n)) {
            Some(name) => format!("No income from {name} in this period"),
            None => "No income from this source in this period".to_owned(),
        };
        col().key("cashflow/receipts").w_full().role("table").label("Income received")
            .child(header.child(row().w(amount_w).justify_end().child(small("Amount"))).child(el().w(if compact { 20.0 } else { 24.0 })))
            .child(col().w_full().gap(4.0).items_center().py(16.0)
                .child(text(words).font(k.ty.ui_medium).color(k.c.text_base))
                .child(crate::ui::buttons::section_action("Show all sources").on_press(|s: &mut App, _: &mut Tx| s.show_all_income_sources()).build(k).key("cashflow/source-all")))
    } else {
        receipts_table(s, k, &shown, &order, compact, visible)
    };
    out.push(col().w_full().gap(12.0).pt(if recent_present(s) { 12.0 } else { 0.0 })
        .border_sides([if recent_present(s) { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0], k.c.border_weak).child(head).child(list));
    let has_scheduled = !s.data.income_schedules.is_empty() || s.data.receipts.iter().any(|r| r.scheduled_origin.is_some());
    let footer = if has_scheduled {
        "Money records scheduled income on its due date. Delete any payment that didn\u{2019}t arrive."
    } else if compact {
        "Enter deposits or one monthly total. Leave out transfers."
    } else {
        "Enter take-home income once, as individual deposits or as a monthly total. Exclude transfers between your accounts."
    };
    out.push(note(k, footer).key("cashflow/income-note"));
    out
}

fn recent_present(s: &App) -> bool {
    !s.data.receipts.is_empty()
}

impl App {
    /// Income from every source.
    pub fn show_all_income_sources(&mut self) {
        self.cashflow.source = None;
    }
}

/// No income in the period (22 / 120): what to record, and the bills that already count.
pub fn no_income(s: &App, k: &Kit, span: Period, f: &Flow, gaps: &[Gap]) -> Vec<El> {
    let sym = s.symbol();
    let period = match s.cashflow.choice(s.today) { Choice::Year(y) => y.to_string(), _ => crate::model::periods::range_words(span) };
    let message = if s.data.pay.people.is_empty() {
        "Enter what arrived after deductions. One total a month is enough.".to_owned()
    } else {
        "Enter what arrived after deductions. One total a month is enough. Money compares it with every bill you log, including loan payments.".to_owned()
    };
    let empty = EmptyState::new(format!("No income recorded for {period}"), message)
        .icon(&icons::COINS).short().action_icon(&icons::PLUS)
        .action("cashflow/empty-add", "Add income", |s: &mut App, tx: &mut Tx| s.open_receipt_form(tx))
        .build(k).key("cashflow/empty");
    let mut out = vec![empty];
    out.extend(super::loans::notes(s, k, gaps, &[], false));
    let small = |w: &str| text(w.to_owned()).font(k.ty.small).color(k.c.text_muted).single_line().align(Align::End).w_full();
    let cell = |e: El| row().grow(1.0).w(0.0).justify_end().child(e);
    let view = crate::ui::buttons::section_action(format!("View {}", crate::model::book::plural(f.bills, "bill")))
        .on_press(crate::instant::switching(move |s: &mut App, tx: &mut Tx| s.show_bills_for(span, false, tx))).build(k).key("cashflow/view-bills");
    let dash = || text("\u{2014}").font(k.ty.ui).color(k.c.text_muted);
    out.push(col().w_full().gap(8.0)
        .child(row().w_full().items_center().child(text(format!("Through {} {}", span.to.month_short(), span.to.day())).font(theme::SECTION_TITLE).color(k.c.text_base).grow(1.0)).child(view))
        .child(row().w_full().h(32.0).items_center().border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
            .child(cell(small("Income"))).child(cell(small("Spent"))).child(cell(small("Kept"))).child(cell(small("Savings rate"))))
        .child(row().w_full().h(44.0).items_center()
            .child(cell(dash())).child(cell(MoneyText::new(f.spent, sym).style(theme::tabular(k.ty.ui_medium)).build(k))).child(cell(dash())).child(cell(dash()))));
    let tail = if s.data.pay.people.is_empty() { "There\u{2019}s no savings rate until you record income." } else { "There\u{2019}s no savings rate until you record income. Choosing a figure from Pay only fills the entry form." };
    out.push(note(k, tail));
    out
}
