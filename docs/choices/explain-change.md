# Explaining a net worth change (issue #28)

Choices made while building Net worth › Saved vs grew › Breakdown without changing the book
format (`model::LEVEL` stays 2).

- **Derived purely from existing Saved vs grew arithmetic (`model::saved_change`).**
  `Data::change_breakdown` shares `model::saved::SpanIndex` and `Data::split_with_index`
  with `Data::split`, indexing the span's linked bills and `paid_in` entries once rather than
  re-implementing Saved vs grew or rescanning every bill per account and interval, and the
  view caches the derived breakdown in `networth::Ui::change_cache`. Every account recorded in
  either snapshot contributes `later_nw − earlier_nw` (assets positive, liabilities negated,
  unrecorded side zero), so `deposits + debt_payments + growth + unexplained == end − start`
  to the exact cent in every case, including missing entries and accounts absent from one or
  an intervening snapshot.
- **Issue text decomposition over mockup netting.** The issue specifies starting from the
  earlier balance and showing net deposits and withdrawals, debt payments, and growth and
  costs, with the October sample's net payments and contributions (`$4,283.13`) plus growth
  and costs (`−$7,800.44`) equaling the `−$3,517.31` change. Splitting explained accounts into
  **Net deposits & withdrawals** (asset `paid`, `+$40.97`), **Debt payments** (liability
  `paid`, `+$4,242.16`, summing with deposits to `+$4,283.13`), and **Growth & costs** (all
  `growth`, `−$7,800.44`) keeps debt interest and costs visible in Growth & costs rather than
  netting them inside a Debt reduction bar, while showing each debt's balance change and
  linked bills inside the opened Debt payments row.
- **Missing inputs kept visually and structurally apart from explained changes.** Accounts
  with no `paid` entry (or missing a balance on the earlier, later, or an intervening
  snapshot) go into a separate amber **Missing inputs** bar and row, never treated as `$0.00`.
  When both explained and unexplained accounts exist, an **Explained changes** subtotal row
  separates them before the final **Total** row. Explicitly recorded `$0.00` entries stay
  explained and are labeled `Recorded as $0.00` inside the opened part.
- **`Breakdown | By account` sits in Net worth's fixed view row.** When on `Saved vs grew`
  (and not on an account or holding detail page), `Breakdown | By account` sits at the
  trailing edge of `networth/view-row` and switches instantly (`instant::Plain::saved_view`),
  mirroring Accounts' `Compare | Balance dates`. Breakdown is the default view on
  `Saved vs grew` and shares the selected snapshot pair (`compare.from`, `compare.to`) with
  Compare and By account; clicking the change line beneath the headline balance on any Net
  worth tab opens Breakdown for the exact pair that line displayed (including an older
  snapshot inspected in Balance dates).
- **Standalone waterfall layout on Breakdown.** Because Breakdown has its own headline change
  figure, snapshot date pickers, and waterfall chart, omitting Net worth's upper
  `summary::block` while viewing Breakdown (when at least two snapshots exist) keeps the
  waterfall and `What changed` table together above the fold at 1180 × 760 and avoids stacking
  two large charts. On `Layout::wide()`, the headline, pickers, and waterfall sit in the left
  column beside the `What changed` table and any open account/bill details on the right.
- **Linked bills counted once and editable in place.** Opening **Debt payments** lists each
  explained debt's linked bills in `[earlier, later)` alongside any Money in and out
  adjustment or entered-only interval amount. Clicking a linked bill opens the existing Edit
  bill dialog directly (hidden in read-only newer books). Pressing Escape collapses any open
  `What changed` parts without leaving Breakdown or resetting the snapshot pair.
