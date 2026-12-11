//! The Accounts view: assets then liabilities, each with a subtotal, every account's latest
//! balance and its change since the previous snapshot. A row opens "Edit account".

use rune::{Cursor, El, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit};

use super::cells::{self, GAP, PAD_X};
use crate::app::App;
use crate::model::{Account, AccountKind, Money};
use crate::ui::section;

pub fn view(s: &App, k: &Kit) -> El {
    let d = &s.data;
    let since = d.previous_snapshot().map(|p| format!("Since {}", p.date.short()));
    let mut columns = vec!["Balance".to_owned()];
    columns.extend(since);
    let mut body = col().w_full().gap(18.0).child(cells::header(k, "Account", &columns));
    let change = d.latest_comparison().map(|c| c.change());
    let now = d.current_totals();
    for (kind, title, total, delta) in [
        (AccountKind::Asset, "Assets", now.assets, change.map(|c| c.assets)),
        (AccountKind::Liability, "Liabilities", now.liabilities, change.map(|c| c.liabilities)),
    ] {
        let rows: Vec<El> = d.active_accounts().filter(|a| a.kind() == kind).map(|a| account_row(s, k, a)).collect();
        if rows.is_empty() {
            continue;
        }
        let liability = kind == AccountKind::Liability;
        let subtotal = d.latest_snapshot().map(|_| (total, delta, before(total, delta)));
        body = body.child(group(s, k, title, subtotal, liability, rows));
    }
    let archived: Vec<&Account> = d.accounts.iter().filter(|a| a.archived).collect();
    if s.networth.show_archived && !archived.is_empty() {
        let rows = archived.iter().map(|a| account_row(s, k, a)).collect();
        body = body.child(group(s, k, "Archived", None, false, rows));
    }
    let trailing = (!archived.is_empty()).then(|| {
        let label = if s.networth.show_archived { "Hide archived".to_owned() } else { format!("Show archived ({})", archived.len()) };
        Button::new(label)
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Regular)
            .on_press(|s: &mut App, _: &mut Tx| s.networth.show_archived = !s.networth.show_archived)
            .build(k)
            .key("networth/show-archived")
    });
    section(k, "networth/accounts", "Accounts", trailing, body)
}

/// The previous value of a total that is now `total` after changing by `delta`.
fn before(total: Money, delta: Option<Money>) -> Option<Money> {
    delta.map(|d| total - d)
}

/// A titled group of rows, with its subtotal and change on the title line.
fn group(s: &App, k: &Kit, title: &str, subtotal: Option<(Money, Option<Money>, Option<Money>)>, liability: bool, rows: Vec<El>) -> El {
    let sym = s.symbol();
    let mut head = row()
        .w_full()
        .gap(GAP)
        .items_center()
        .px(PAD_X)
        .pb(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.c.border_base)
        .child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base).grow(1.0).shrink().min_w(0.0).role("heading"));
    if let Some((total, delta, old)) = subtotal {
        head = head.child(cells::amount(k, sym, Some(total), true));
        if let Some(delta) = delta {
            let ratio = old.and_then(|o| o.change_ratio(total));
            head = head.child(cells::change(k, sym, delta, ratio, liability, true));
        }
    }
    col().key(format!("networth/group-{}", title.to_lowercase())).w_full().child(head).children(rows)
}

fn account_row(s: &App, k: &Kit, a: &Account) -> El {
    let d = &s.data;
    let sym = s.symbol();
    let st = d.account_status(a.id);
    let latest = d.latest_snapshot().map(|l| l.date);
    let mut sub = a.category.label().to_owned();
    if let (Some(as_of), Some(latest)) = (st.as_of, latest)
        && as_of != latest
    {
        sub = format!("{sub} · last recorded {}", as_of.short());
    }
    let name_ink = if a.archived { k.c.text_muted } else { k.c.text_base };
    let names = col()
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .gap(1.0)
        .child(text(a.name.clone()).font(k.ty.ui_medium).color(name_ink).single_line().truncate())
        .child(text(sub).font(k.ty.small).color(k.c.text_muted).single_line().truncate());
    let balance = match st.balance {
        Some(m) => cells::amount(k, sym, Some(m), false),
        None => col().w(cells::AMOUNT_W).child(
            text("No balance yet").font(k.ty.small).color(k.c.text_faint).align(rune::Align::End).w_full().single_line(),
        ),
    };
    let mut r = row()
        .key(format!("networth/account-{}", a.id))
        .w_full()
        .min_h(44.0)
        .py(6.0)
        .px(PAD_X)
        .gap(GAP)
        .items_center()
        .radius(k.radius.md)
        .hover_fill(k.c.hover)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .label(format!("{}, {}", a.name, st.balance.map(|m| m.format(sym)).unwrap_or_else(|| "no balance yet".into())))
        .help("Edit account")
        .on_press({
            let id = a.id;
            move |s: &mut App, _: &mut Tx| s.open_edit_account(id)
        })
        .child(names)
        .child(balance);
    if d.previous_snapshot().is_some() {
        r = r.child(match (st.change, st.is_new, a.archived) {
            (_, _, true) => cells::note(k, "Archived"),
            (Some(c), _, _) => cells::change(k, sym, c, st.ratio, a.is_liability(), false),
            (None, true, _) => cells::note(k, "New"),
            (None, false, _) => cells::note(k, ""),
        });
    }
    r
}
