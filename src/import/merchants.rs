//! Merchants view (design `45341fff...png`): groups matching descriptions across accounts,
//! expands to inspect individual charges, and lets you apply a category to one or all in view.
//!
//! Uses inline expanded cards for normal imports (matching the design) and `El::virtual_rows`
//! with a pinned expanded card when an import has more than 60 distinct merchant groups so 5,000+
//! row imports stay fast.

use std::borrow::Cow;
use std::rc::Rc;

use rune::{Align, Cursor, El, ScrollSpec, Tx, col, icon, row, text};
use rune_kit::Kit;

use super::copy::{account_label, row_badge, row_category_text};
use crate::app::App;
use crate::model::book::plural;
use crate::model::csv_import::{
    ImportReview, ImportRowId, MerchantGroup, ReviewReason, ReviewRow, RowBucket, RowState,
    SkipReason,
};
use crate::ui::{Layout, MoneyText, icons, theme};

const VIRTUAL_THRESHOLD: usize = 60;

#[derive(Clone)]
enum Item {
    OtherHeading,
    Group(MerchantGroup),
}

pub fn view(s: &App, k: &Kit, layer: &mut Vec<El>, draft: &ImportReview, layout: Layout) -> El {
    let width = layout.width;
    let groups = draft.merchant_groups(&s.import.filter);
    if groups.is_empty() {
        return super::transactions::empty_filtered(k);
    }

    let has_main = groups.iter().any(|g| !g.is_other_activity);
    let has_other = groups.iter().any(|g| g.is_other_activity);
    let mut items = Vec::with_capacity(groups.len() + usize::from(has_main && has_other));
    let mut inserted_heading = false;
    for g in groups {
        if g.is_other_activity && has_main && !inserted_heading {
            items.push(Item::OtherHeading);
            inserted_heading = true;
        }
        items.push(Item::Group(g));
    }

    if items.len() > VIRTUAL_THRESHOLD {
        return virtual_merchants(s, k, layer, draft, items, layout);
    }

    let last = items.len().saturating_sub(1);
    let children: Vec<El> = items
        .iter()
        .enumerate()
        .map(|(idx, item)| match item {
            Item::OtherHeading => other_heading(k),
            Item::Group(g) => {
                let open = s.import.detail_open
                    && s.import.selected.is_some_and(|id| g.rows.contains(&id));
                group_card(s, k, layer, draft, g, open, idx == last, width)
            }
        })
        .collect();

    let scroll = k.scroll_bar(
        col()
            .key("import/merchants/scroll")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .pb(12.0)
            .scroll(ScrollSpec::default())
            .children(children),
    );
    col().key("import/merchants").w_full().grow(1.0).min_h(0.0).child(scroll)
}

fn virtual_merchants(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    items: Vec<Item>,
    layout: Layout,
) -> El {
    let width = layout.width;
    let compact = layout.height < 640.0;
    let selected_group = s.import.detail_open.then(|| {
        let sel = s.import.selected?;
        items.iter().find_map(|it| match it {
            Item::Group(g) if g.rows.contains(&sel) => Some(g.clone()),
            _ => None,
        })
    }).flatten();

    let list = Rc::new(items);
    let count = list.len();
    let kit = k.clone();
    let version = (
        draft.revision,
        s.data_revision,
        draft.rows.len(),
        s.import.filter.account,
        s.import.filter.bucket,
        s.import.selected,
        s.import.detail_open,
        s.hide_amounts,
        width as i32,
    );
    let list_for_key = list.clone();
    let rows_el = col()
        .key("import/merchants/vlist")
        .w_full()
        .growth(rune::GrowthSpec::default())
        .virtual_rows(
            count,
            58.0,
            move |_: &App, i| match list_for_key.get(i) {
                Some(Item::OtherHeading) => Cow::Borrowed("import/merchants/other-heading"),
                Some(Item::Group(g)) => Cow::Owned(format!(
                    "import/mgroup-{}-{}",
                    usize::from(g.is_other_activity),
                    g.rows.first().map_or(i as u64, |r| r.0)
                )),
                None => Cow::Owned(format!("import/mgroup-empty-{i}")),
            },
            move |s: &App, i| {
                let Some(draft) = s.data.import.draft.as_ref() else { return rune::el() };
                match list.get(i) {
                    Some(Item::OtherHeading) => other_heading(&kit),
                    Some(Item::Group(g)) => {
                        let open = s.import.detail_open
                            && s.import.selected.is_some_and(|id| g.rows.contains(&id));
                        group_header(s, &kit, draft, g, open, i + 1 == count, width)
                    }
                    None => rune::el(),
                }
            },
        )
        .virtual_rows_version(version);

    let scroll = k.scroll_bar(
        col()
            .key("import/merchants/scroll")
            .w_full()
            .grow(1.0)
            .min_h(if compact { 76.0 } else { 120.0 })
            .scroll(ScrollSpec::default())
            .child(rows_el),
    );
    let mut root = col()
        .key("import/merchants")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(if compact { 8.0 } else { 12.0 })
        .child(scroll);
    if let Some(g) = selected_group {
        root = root.child(expanded_panel(s, k, layer, draft, &g, layout));
    }
    root
}

fn other_heading(k: &Kit) -> El {
    text("Other activity")
        .key("import/merchants/other-heading")
        .font(theme::SECTION_TITLE)
        .color(k.c.text_base)
        .role("heading")
        .mt(16.0)
        .mb(4.0)
}

#[allow(clippy::too_many_arguments)]
fn group_card(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    g: &MerchantGroup,
    open: bool,
    last: bool,
    width: f32,
) -> El {
    let key = format!(
        "import/mgroup-{}-{}",
        usize::from(g.is_other_activity),
        g.rows.first().map_or(0, |r| r.0)
    );
    let head = group_header(s, k, draft, g, open, true, width);
    if !open {
        return theme::row_rule(k, col().key(key).w_full().child(head), last);
    }
    col()
        .key(key)
        .w_full()
        .my(4.0)
        .radius(12.0)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak)
        .child(head)
        .child(expanded_body(s, k, layer, draft, g, width, (g.rows.len() > 6).then_some(202.0), None))
}

fn expanded_panel(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    g: &MerchantGroup,
    layout: Layout,
) -> El {
    let (rows_max, fields_max) = if layout.height < 640.0 {
        (66.0, 86.0)
    } else if layout.height < 900.0 {
        (100.0, 148.0)
    } else {
        (236.0, 260.0)
    };
    col()
        .key("import/merchants/expanded-panel")
        .w_full()
        .radius(12.0)
        .fill(theme::tint(k))
        .border(1.0, k.c.border_weak)
        .pt(8.0)
        .child(expanded_body(s, k, layer, draft, g, layout.width, Some(rows_max), Some(fields_max)))
}

fn group_header(
    s: &App,
    k: &Kit,
    draft: &ImportReview,
    g: &MerchantGroup,
    open: bool,
    last: bool,
    width: f32,
) -> El {
    let rows: Vec<&ReviewRow> = g.rows.iter().filter_map(|&id| draft.row(id)).collect();
    let Some(&first) = rows.first() else { return rune::el() };
    let target_id = rows
        .iter()
        .find(|r| r.state.bucket() == RowBucket::ToReview)
        .copied()
        .unwrap_or(first)
        .id;
    let first_id = first.id;
    let group_ids = g.rows.clone();

    let ask = g.to_review > 0;
    let all_skipped = g.skipped == g.rows.len();
    let is_income = rows.iter().all(|r| r.is_income_row());
    let is_transfer = matches!(first.state, RowState::Skipped(SkipReason::Transfer { .. }));

    let sym = s.money_fmt();
    let subtext = if !sym.is_hidden() && g.refunds > 0 && g.refunds < g.rows.len() {
        "Purchase and refund".to_owned()
    } else if !sym.is_hidden() && g.refunds > 0 {
        if g.refunds == 1 { "Refund".to_owned() } else { plural(g.refunds, "refund") }
    } else if is_transfer {
        "Between accounts".to_owned()
    } else if matches!(first.state, RowState::Skipped(SkipReason::AlreadyImported { .. })) {
        "Already imported".to_owned()
    } else if g.is_other_activity {
        account_label(s, first.source_account)
    } else if sym.is_hidden() {
        plural(g.rows.len(), "transaction")
    } else {
        plural(g.rows.len(), "purchase")
    };

    let (status_glyph, status_color, status_text) = if all_skipped {
        (&icons::MINUS, k.c.text_muted, first.state.label().to_owned())
    } else if ask {
        let active = rows.iter().find(|r| r.state.bucket() == RowBucket::ToReview).copied().unwrap_or(first);
        let label = match &active.state {
            RowState::ToReview { reason: ReviewReason::PossibleDuplicate { .. }, .. } => "Compare",
            RowState::ToReview { reason: ReviewReason::Deposit { matches }, .. } => {
                if matches.is_empty() { "Income?" } else { "Compare" }
            }
            RowState::ToReview { reason: ReviewReason::IncompleteSplit { .. }, .. } => "Finish split",
            _ => "Choose category",
        };
        (&icons::ALERT_CIRCLE, k.c.warning.fg, label.to_owned())
    } else {
        let mut cats: Vec<String> = rows
            .iter()
            .filter(|r| r.state.bucket() != RowBucket::Skipped)
            .map(|r| row_category_text(s, r))
            .collect();
        cats.sort();
        cats.dedup();
        let cat_label = if cats.len() == 1 { cats.remove(0) } else { "Mixed".to_owned() };
        (&icons::OK_CIRCLE, theme::gain(k), cat_label)
    };

    let display_total = g.total;
    let total_el = if is_income {
        let ink = if sym.is_hidden() { k.c.text_base } else { theme::gain(k) };
        text(sym.format_prefixed("+", display_total))
            .font(theme::tabular(k.ty.ui_medium))
            .color(ink)
            .w(96.0)
            .align(Align::End)
            .single_line()
    } else {
        let mt = MoneyText::new(display_total, sym).compact_if_huge().style(k.ty.ui_medium);
        let mt = if all_skipped { mt.muted() } else { mt };
        mt.column(k, 96.0)
    };

    let chev = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let status_w = if width < 620.0 { 148.0 } else { 170.0 };

    let payee_shown = super::mapping_view::mask_if_amount(&g.payee, sym);
    let btn = row()
        .key(format!("import/mgroup-head-{}", first_id.0))
        .w_full()
        .min_h(58.0)
        .px(12.0)
        .gap(12.0)
        .items_center()
        .radius(if open { 12.0 } else { 8.0 })
        .cursor(Cursor::Pointer)
        .focusable(true)
        .press_on_return()
        .hover_fill(k.c.hover).press_fill(k.c.pressed)
        .role("button")
        .expanded(open)
        .label(format!("{payee_shown}, {subtext}, {status_text}"))
        .on_press(move |s: &mut App, _: &mut Tx| {
            let currently_open = s.import.detail_open
                && s.import.selected.is_some_and(|id| group_ids.contains(&id));
            if currently_open {
                s.close_import_detail();
            } else {
                s.select_import_row(target_id, true);
            }
        })
        .child(icon(chev, 12.0).color(k.c.icon_muted).a11y_hidden())
        .child(row_badge(s, k, draft, first).disc(32.0))
        .child(
            col()
                .grow(1.0)
                .w(0.0)
                .min_w(0.0)
                .child(text(payee_shown).font(k.ty.ui_medium).color(k.c.text_base).single_line().truncate())
                .child(text(subtext).font(k.ty.small).color(k.c.text_muted).single_line().truncate()),
        )
        .child(
            row()
                .w(status_w)
                .gap(4.0)
                .items_center()
                .child(icon(status_glyph, 16.0).color(status_color).a11y_hidden())
                .child(
                    text(status_text)
                        .font(k.ty.ui)
                        .color(if ask { k.c.warning.fg } else if all_skipped { k.c.text_muted } else { k.c.text_base })
                        .single_line()
                        .truncate(),
                ),
        )
        .child(total_el);

    let line = k.focus_ring(crate::ui::describe_row(btn), 2.0, 1.0);
    if open || last { line } else { theme::row_rule(k, line, false) }
}

#[allow(clippy::too_many_arguments)]
fn expanded_body(
    s: &App,
    k: &Kit,
    layer: &mut Vec<El>,
    draft: &ImportReview,
    g: &MerchantGroup,
    width: f32,
    rows_max_h: Option<f32>,
    fields_max_h: Option<f32>,
) -> El {
    let rows: Vec<&ReviewRow> = g.rows.iter().filter_map(|&id| draft.row(id)).collect();
    let active = s
        .import
        .selected
        .and_then(|id| rows.iter().copied().find(|r| r.id == id))
        .or_else(|| rows.first().copied());
    let Some(active) = active else { return rune::el() };
    let Some(active_parsed) = draft.parsed(active) else { return rune::el() };
    let sym = s.money_fmt();
    let multi = rows.len() > 1;
    let show_acct = width >= 620.0;

    let lines = rows.iter().filter_map(|r| {
        let p = draft.parsed(r)?;
        let rid: ImportRowId = r.id;
        let is_active = multi && r.id == active.id;
        let display_amt = if r.is_income_row() {
            let ink = if sym.is_hidden() { k.c.text_base } else { theme::gain(k) };
            text(sym.format_prefixed("+", -p.amount))
                .font(theme::tabular(k.ty.small_medium))
                .color(ink)
                .w(88.0)
                .align(Align::End)
                .single_line()
        } else if matches!(r.state, RowState::Skipped(SkipReason::Transfer { .. })) {
            MoneyText::new(p.amount.abs(), sym).muted().style(k.ty.small_medium).column(k, 88.0)
        } else {
            MoneyText::new(p.amount, sym).style(k.ty.small_medium).column(k, 88.0)
        };
        let orig = super::mapping_view::mask_if_amount(&p.display_description(), sym);
        let mut line = row()
            .key(format!("import/mgroup-row-{}", rid.0))
            .w_full()
            .min_h(32.0)
            .px(8.0)
            .py(4.0)
            .gap(8.0)
            .items_center()
            .radius(8.0)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .press_on_return()
            .role("button")
            .label(format!("{}, {}, {}", p.date.short(), orig, account_label(s, r.source_account)))
            .on_press(move |s: &mut App, _: &mut Tx| s.select_import_row(rid, true))
            .child(text(p.date.short()).font(theme::tabular(k.ty.small)).color(k.c.text_muted).w(86.0).single_line())
            .child(
                text(orig)
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .single_line()
                    .truncate()
                    .grow(1.0)
                    .w(0.0)
                    .min_w(0.0),
            );
        if show_acct {
            line = line.child(
                text(account_label(s, r.source_account))
                    .font(k.ty.small)
                    .color(k.c.text_base)
                    .w(140.0)
                    .single_line()
                    .truncate(),
            );
        }
        line = line.child(display_amt);
        let line = if is_active { line.fill(theme::selected(k)) } else { line.hover_fill(k.c.hover).press_fill(k.c.pressed) };
        Some(k.focus_ring(crate::ui::describe_row(line), 2.0, 1.0))
    });

    let pad_l = if width < 680.0 { 16.0 } else { 32.0 };
    let rows_list = col().w_full().gap(4.0).children(lines);
    let rows_el = match rows_max_h {
        Some(h) => k.scroll_bar(rows_list.max_h(h).scroll(ScrollSpec::default())),
        None => rows_list,
    };
    col()
        .w_full()
        .pl(pad_l)
        .pr(16.0)
        .pb(if fields_max_h.is_some() { 8.0 } else { 12.0 })
        .gap(8.0)
        .child(rows_el)
        .child(super::detail::detail_body(s, k, layer, draft, active, active_parsed, fields_max_h))
}
