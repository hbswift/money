//! "Import transactions" review page (designs `971536ec...png`, `45341fff...png`).

use std::collections::HashSet;

use rune::{Align, Cursor, Cx, El, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SegmentedControl, Select, SelectOption};

use super::ImportView;
use super::copy::{account_label, date_range_words};
use crate::app::App;
use crate::instant::{PickNow, switching};
use crate::model::CategoryId;
use crate::model::book::plural;
use crate::model::csv_import::{
    ImportReview, ImportRowId, ReviewAction, RowBucket, RowState, SkipReason, SourceAccountId,
};
use crate::ui::{Banner, EmptyState, Layout, MoneyText, Screen, TopBar, buttons, icons, theme};

/// The full Import transactions review screen.
pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen {
    let layout = Layout::new(s, cx);
    let Some(draft) = s.data.import.draft.as_ref() else {
        return TopBar::new("Import transactions").over(col().w_full());
    };

    let back = buttons::back(
        k,
        "Expenses",
        switching(|s: &mut App, _: &mut Tx| s.leave_import_draft()),
    )
    .key("import/back");
    let files_btn = buttons::secondary(plural(draft.files.len(), "file"))
        .icon(&icons::FILE)
        .on_press(|s: &mut App, _: &mut Tx| s.open_csv_import(true))
        .build(k)
        .key("import/files-button");
    let rules_btn = buttons::secondary("Rules")
        .icon(&icons::SLIDERS)
        .on_press(|s: &mut App, _: &mut Tx| s.import.rules_open = true)
        .build(k)
        .key("import/rules-button");

    let view_idx = usize::from(s.import.view == ImportView::Merchants);
    let view_tabs = SegmentedControl::new(&["Transactions", "Merchants"], Some(view_idx))
        .label("Group transactions")
        .as_tabs()
        .scrolls(false)
        .width(Some(theme::segments_width(k, &["Transactions", "Merchants"])))
        .on_pick_now(|s: &mut App, i: usize, _: &mut Tx| {
            s.import.view = if i == 1 { ImportView::Merchants } else { ImportView::Transactions };
        })
        .build(&theme::segments(k))
        .key("import/view-tabs");

    let acct_filter = account_filter(s, k, layer, draft);
    let fixed_row = crate::ui::view_row("import/view-row", view_tabs, Some(acct_filter));

    let mut header = TopBar::new("Import transactions")
        .back(back)
        .action(files_btn)
        .action(rules_btn)
        .fixed_row(fixed_row);
    let range = date_range_words(draft);
    if !range.is_empty() {
        header = header.subtitle(range);
    }

    let ctx = s.data.import_context(s.today);
    let preview = draft.posting_preview(&ctx);
    let counts = draft.counts(s.import.filter.account);
    let selected_ids = if s.import.view == ImportView::Transactions {
        s.selected_import_rows()
    } else {
        Vec::new()
    };

    let all_already_imported = !draft.rows.is_empty()
        && draft
            .rows
            .iter()
            .all(|r| matches!(r.state, RowState::Skipped(SkipReason::AlreadyImported { .. })));

    let mut center = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .max_w(layout.content_max())
        .gap(10.0)
        .pt(crate::ui::PAGE_TOP)
        .child(stat_bar(s, k, counts));

    let err_count = draft.row_error_count();
    if err_count > 0 {
        center = center.child(row_errors_banner(k, err_count));
    }
    if draft.overlapping_rows_collapsed > 0 {
        let n = draft.overlapping_rows_collapsed;
        let msg = if n == 1 {
            "1 row is in more than one file and is counted once.".to_owned()
        } else {
            format!("{n} rows are in more than one file and are counted once.")
        };
        center = center.child(
            Banner::Info
                .row(k, true)
                .key("import/overlap-note")
                .child(icon(&icons::INFO, 15.0).color(k.c.icon_muted).a11y_hidden())
                .child(text(msg).font(k.ty.small).color(k.c.text_muted).wrap().grow(1.0).w(0.0)),
        );
    }
    if let Some(recheck) = &s.import.recheck {
        center = center.child(recheck_banner(k, &recheck.changes));
    }
    if let Some(msg) = &s.import.feedback {
        center = center.child(
            Banner::Info
                .row(k, true)
                .key("import/feedback")
                .child(text(msg.clone()).font(k.ty.small).color(k.c.text_base).wrap().grow(1.0).w(0.0))
                .child(
                    buttons::section_action("Dismiss")
                        .on_press(|s: &mut App, _: &mut Tx| s.import.feedback = None)
                        .build(k)
                        .key("import/feedback/dismiss"),
                ),
        );
    }
    if all_already_imported {
        center = center.child(
            Banner::Info
                .row(k, true)
                .key("import/nothing-new")
                .child(icon(&icons::OK_CIRCLE, 16.0).color(theme::gain(k)).a11y_hidden())
                .child(
                    text("Nothing new in these files \u{2014} every transaction was already imported. Select any row below if you want to add it separately.")
                        .font(k.ty.small)
                        .color(k.c.text_base)
                        .wrap()
                        .grow(1.0)
                        .w(0.0),
                ),
        );
    }
    if selected_ids.len() > 1 {
        center = center.child(bulk_bar(s, k, layer, &selected_ids));
    }

    let list_area = if draft.rows.is_empty() {
        EmptyState::new(
            "Nothing new in these files",
            "There are no readable transactions in the selected CSV files. Choose different files or check row errors.",
        )
        .icon(&icons::FILE)
        .action("import/empty/choose", "Choose files", |s: &mut App, _: &mut Tx| s.open_csv_import(true))
        .build(k)
        .key("import/empty-files")
    } else {
        match s.import.view {
            ImportView::Transactions => super::transactions::view(s, k, layer, draft, layout, selected_ids.len()),
            ImportView::Merchants => super::merchants::view(s, k, layer, draft, layout.width),
        }
    };
    center = center.child(list_area);

    let body = col()
        .key("import/page")
        .w_full()
        .h_full()
        .min_h(0.0)
        .on_drop_files(|s: &mut App, paths, _| s.drop_csv_files(paths))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .items_center()
                .px(theme::PAGE_PAD)
                .pb(10.0)
                .child(center),
        )
        .child(footer(s, k, &preview, layout));

    header.over(body)
}

fn account_filter(s: &App, k: &Kit, layer: &mut Vec<El>, draft: &ImportReview) -> El {
    let mut seen = HashSet::new();
    let mut opts = vec![SelectOption::new("all", "All accounts")];
    for f in &draft.files {
        if seen.insert(f.source_account) {
            opts.push(SelectOption::new(f.source_account.0.to_string(), account_label(s, f.source_account)));
        }
    }
    let cur = s.import.filter.account.map_or_else(|| "all".to_owned(), |a| a.0.to_string());
    let mut look = k.clone();
    look.c.text_base = k.c.text_muted;
    let sel = Select::options("import/account-filter", &opts)
        .label("Filter by account")
        .current(Some(&cur))
        .open_state(&s.import.account_menu, |s: &mut App| &mut s.import.account_menu)
        .on_choose(|s: &mut App, val: &str, _: &mut Tx| {
            s.import.filter.account = val.parse::<u64>().ok().map(SourceAccountId);
            s.sync_import_selection();
        })
        .build(&look, layer)
        .max_w(200.0);
    row().h(30.0).items_center().mr(-4.0).child(sel)
}

fn stat_bar(s: &App, k: &Kit, counts: crate::model::csv_import::StatusCounts) -> El {
    let items: [(Option<RowBucket>, &str, usize, rune::Color); 4] = [
        (None, "All transactions", counts.all, k.c.text_base),
        (Some(RowBucket::Ready), "Ready", counts.ready, theme::gain(k)),
        (Some(RowBucket::ToReview), "To review", counts.to_review, theme::amber(k)),
        (Some(RowBucket::Skipped), "Skipped", counts.skipped, k.c.text_muted),
    ];
    let tabs = items.into_iter().enumerate().map(|(i, (bucket, title, n, num_color))| {
        let active = s.import.filter.bucket == bucket;
        let key = match bucket {
            None => "import/stat/all",
            Some(RowBucket::Ready) => "import/stat/ready",
            Some(RowBucket::ToReview) => "import/stat/review",
            Some(RowBucket::Skipped) => "import/stat/skipped",
        };
        let btn = col()
            .key(key)
            .w_full()
            .pl(if i == 0 { 0.0 } else { 16.0 })
            .pb(10.0)
            .gap(2.0)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .press_on_return()
            .role("button")
            .label(format!("{title}, {n}"))
            .border_sides(
                [0.0, 0.0, if active { 2.0 } else { 0.0 }, 0.0],
                k.c.text_accent,
            )
            .on_press(move |s: &mut App, _: &mut Tx| {
                s.import.filter.bucket = bucket;
                s.sync_import_selection();
            })
            .child(
                text(title)
                    .font(k.ty.small_medium)
                    .color(if active { k.c.text_accent } else { k.c.text_muted })
                    .single_line()
                    .truncate(),
            )
            .child(
                text(crate::model::group_thousands(n as u64))
                    .font(theme::tabular(theme::TILE_FIGURE))
                    .color(num_color)
                    .single_line(),
            );
        let slot = col()
            .grow(1.0)
            .w(0.0)
            .min_w(0.0)
            .child(k.focus_ring(btn, 2.0, 1.0));
        if i == 0 {
            slot
        } else {
            slot.border_sides([0.0, 0.0, 0.0, 1.0], k.c.border_weak)
        }
    });
    row()
        .key("import/stats")
        .w_full()
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_weak)
        .children(tabs)
}

fn row_errors_banner(k: &Kit, count: usize) -> El {
    let verb = if count == 1 { "was" } else { "were" };
    Banner::Warning
        .row(k, true)
        .key("import/row-errors-banner")
        .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
        .child(
            text(format!("{} couldn\u{2019}t be read and {verb} left out.", plural(count, "row")))
                .font(k.ty.small)
                .color(k.c.text_base)
                .wrap()
                .grow(1.0)
                .w(0.0),
        )
        .child(
            buttons::section_action("View errors")
                .on_press(|s: &mut App, _: &mut Tx| s.import.errors_open = true)
                .build(k)
                .key("import/row-errors-banner/open"),
        )
}

fn recheck_banner(k: &Kit, changes: &[String]) -> El {
    Banner::Warning
        .row(k, true)
        .key("import/recheck-banner")
        .child(icon(&icons::WARNING, 16.0).color(k.c.warning.fg))
        .child(
            text(format!("The book changed before posting: {}", changes.join(" ")))
                .font(k.ty.small)
                .color(k.c.text_base)
                .wrap()
                .grow(1.0)
                .w(0.0),
        )
        .child(
            buttons::section_action("Dismiss")
                .on_press(|s: &mut App, _: &mut Tx| s.import.recheck = None)
                .build(k)
                .key("import/recheck-banner/dismiss"),
        )
}

fn bulk_bar(s: &App, k: &Kit, layer: &mut Vec<El>, selected: &[ImportRowId]) -> El {
    let eligible_tags = s.eligible_bulk_tag_rows();
    let count = selected.len();
    let active_cats: Vec<SelectOption> = s
        .data
        .categories
        .iter()
        .filter(|c| !c.archived)
        .map(|c| SelectOption::new(c.id.0.to_string(), c.name.clone()))
        .collect();
    let ids_for_cat = selected.to_vec();
    let ids_for_skip = selected.to_vec();
    let controls_kit = theme::inset_controls(k);

    let cat_sel = Select::options("import/bulk/category", &active_cats)
        .label("Set category for selected rows")
        .placeholder("Set category")
        .current(None)
        .open_state(&s.import.bulk_cat_menu, |s: &mut App| &mut s.import.bulk_cat_menu)
        .on_choose(move |s: &mut App, val: &str, _: &mut Tx| {
            if let Ok(raw) = val.parse::<u64>() {
                s.run_import_step(ReviewAction::SetCategoryRows {
                    rows: ids_for_cat.clone(),
                    category: CategoryId(raw),
                });
            }
        })
        .build(&controls_kit, layer);

    let tags_btn = buttons::section_action("Tags")
        .disabled(eligible_tags.is_empty())
        .on_press(|s: &mut App, _: &mut Tx| {
            s.import.bulk_tags_open = !s.import.bulk_tags_open;
            s.import.bulk_tags.typing.error = None;
        })
        .build(&controls_kit)
        .key("import/bulk/tags-toggle");

    let skip_btn = buttons::section_action("Skip")
        .on_press(move |s: &mut App, _: &mut Tx| {
            s.run_import_step(ReviewAction::Skip { rows: ids_for_skip.clone() });
        })
        .build(&controls_kit)
        .key("import/bulk/skip");

    let clear_btn = buttons::section_action("Clear")
        .on_press(|s: &mut App, _: &mut Tx| s.clear_import_multi_select())
        .build(&controls_kit)
        .key("import/bulk/clear");

    let top = row()
        .w_full()
        .gap(10.0)
        .items_center()
        .flex_wrap()
        .child(text(format!("{count} selected")).font(k.ty.ui_medium).color(k.c.text_base))
        .child(cat_sel)
        .child(tags_btn)
        .child(skip_btn)
        .child(el().grow(1.0))
        .child(clear_btn);

    let mut bar = col()
        .key("import/bulk-bar")
        .w_full()
        .px(14.0)
        .py(8.0)
        .gap(8.0)
        .radius(10.0)
        .fill(theme::selected(k))
        .border(1.0, k.c.border_weak)
        .child(top);

    if s.import.bulk_tags_open && !eligible_tags.is_empty() {
        let common = s.bulk_common_tags(&eligible_tags);
        bar = bar.child(super::tags::bulk_field(s, k, layer, &common));
        if eligible_tags.len() < count {
            bar = bar.child(
                text(format!(
                    "Tags apply to the {} purchase/refund rows selected (deposits don\u{2019}t take tags).",
                    eligible_tags.len()
                ))
                .font(k.ty.small)
                .color(k.c.text_muted),
            );
        }
    }
    bar
}

fn footer(s: &App, k: &Kit, preview: &crate::model::csv_import::PostingPreview, layout: Layout) -> El {
    let sym = s.symbol();
    let can_post = preview.can_post();
    let post_reason = if preview.to_review > 0 {
        format!("Review {} left before posting.", plural(preview.to_review, "transaction"))
    } else if !can_post {
        "Nothing new to post.".to_owned()
    } else {
        String::new()
    };

    let narrow = layout.width < 680.0;
    let fig_style = if narrow { theme::body(15.0, 620.0, 19.0) } else { theme::body(16.5, 620.0, 21.0) };
    let totals = row()
        .gap(if narrow { 14.0 } else { 24.0 })
        .items_center()
        .child(
            col()
                .gap(1.0)
                .child(text("Spending to add").font(k.ty.small).color(k.c.text_muted).single_line())
                .child(MoneyText::new(preview.spending_added, sym).style(fig_style).align_start().build(k)),
        )
        .child(
            col()
                .gap(1.0)
                .child(text("Income to add").font(k.ty.small).color(k.c.text_muted).single_line())
                .child(
                    text(preview.income_added.format(sym))
                        .font(theme::tabular(fig_style))
                        .color(if preview.income_added.is_positive() { theme::gain(k) } else { k.c.text_base })
                        .align(Align::Start)
                        .single_line(),
                ),
        );

    let mut save_draft = buttons::secondary("Save draft")
        .on_press(|s: &mut App, _: &mut Tx| s.import.draft_saved = true);
    if narrow {
        save_draft = save_draft.control_size(rune_kit::ControlSize::Small);
    }

    let mut actions = row()
        .gap(if narrow { 6.0 } else { 8.0 })
        .items_center()
        .flex_wrap()
        .child(save_draft.build(k).key("import/footer/save-draft"));
    if preview.to_review > 0 {
        let mut next_btn = buttons::secondary("Next to review")
            .trailing_with(|color| icon(&icons::ARROW_RIGHT, 14.0).color(color))
            .on_press(|s: &mut App, tx: &mut Tx| s.jump_next_to_review(tx));
        if narrow {
            next_btn = next_btn.control_size(rune_kit::ControlSize::Small);
        }
        actions = actions.child(next_btn.build(k).key("import/footer/next-review"));
    }
    let mut review_post = buttons::primary("Review and post")
        .disabled(!can_post)
        .on_press(|s: &mut App, _: &mut Tx| s.import.post_dialog = Some(Default::default()));
    if narrow {
        review_post = review_post.control_size(rune_kit::ControlSize::Small);
    }
    if !post_reason.is_empty() {
        review_post = review_post.help(post_reason);
    }
    actions = actions.child(review_post.build(k).key("import/footer/review-post"));

    let inner = row()
        .w_full()
        .max_w(layout.content_max())
        .min_h(if narrow { 54.0 } else { 68.0 })
        .py(if narrow { 8.0 } else { 10.0 })
        .gap(if narrow { 8.0 } else { 12.0 })
        .items_center()
        .flex_wrap()
        .child(totals)
        .child(el().grow(1.0))
        .child(actions);

    col()
        .key("import/footer")
        .w_full()
        .fill(k.c.bg_base)
        .items_center()
        .px(theme::PAGE_PAD)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.c.border_weak)
        .child(inner)
}
