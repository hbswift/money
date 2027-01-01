# Exploring spending trends for a category or payee (issue #37)

Choices made while building Expenses › Trends without changing the book format
(`model::LEVEL` stays 2).

- **Shared bill selection, window resolution, and payee grouping.** `Data::trend_catalog` and
  `Data::spending_trend` (`src/model/spending_trend.rs`, `spending_trend_calc.rs`) reuse
  `model::spending::BillSelection`, `Data::window_for`, `model::periods::{buckets, average}`,
  `model::payees::{key, tidy, label}`, and `model::spending_change::PercentChange`. Every
  month's bills sum to its plotted point to the cent, plotted months sum to the subject's full
  total to the cent, and breakdown rows reconcile to `full_total`, `current_total`, and
  `prior_total` to the cent. Both `TrendCatalog` and `SpendingTrend` cache in
  `expenses::summary::Caches` so hover and month switches never rescan `Data::bills`.
- **Five-tab view row stays on one line at 860×560.** Adding **Trends** after **What changed?**
  brings the tab strip to 398 pt and `All spending | Utilities only` to 180 pt (589 pt available
  with the default 207 pt sidebar), so all five tabs and the scope switch remain on a single
  32-pt row. **By category / By payee** sits beside the category/payee picker in the page body,
  and the toolbar keeps `period::picker`, `Categories`, and `Add bill` so switching tabs never
  shifts the toolbar.
- **Rolling average, incomplete months, record gaps, and before-records months.** Each calendar
  month bucket is classified from the book's actual bill history (unfiltered `Data::bills` for
  record existence, so an active tag filter never mislabels a month with other bills as a gap
  in the book's records):
  - `BeforeRecords`: strictly before the month of the book's earliest recorded bill.
  - `Incomplete`: month in progress as of `today`, partial start/end of a rolling or custom
    range, or a future month included because of a future-dated bill. Trailing empty future
    months starting strictly after `today` are trimmed while preserving exact cent totals.
  - `RecordGap`: complete month after records began with zero bills recorded anywhere in the
    book.
  - `Complete`: complete month with book records (including genuine `$0.00` months for a
    category or payee when other bills exist in the book).
  The 3-month rolling average averages strictly the 3 consecutive whole calendar months
  ending at each complete month (drawing on earlier recorded calendar months from before the
  chosen period when available, and drawing no point wherever fewer than 3 consecutive complete
  months with records exist—such as at the start of records or immediately after a record gap).
  A short caption beneath the chart states this rule and notes any months without a point
  (incomplete, gap, or before-records months). A fixed-height single-line strip above the chart
  previews hovered or keyboard-focused months without shifting the chart or repeating the
  selected month card's figures at rest. Prior-year ticks on partial or to-date buckets compare
  like-for-like dates (matching issue #37's "Both Novembers include only the first 20 days"),
  stating the exact prior-year date span when clipped. When a non-calendar period's matched
  comparison window differs from the full period, `"Which dates are compared?"` shows the
  selected subject's own totals and the breakdown labels its change column `Matched change`
  alongside the matched date totals.
- **Extended `MonthBars` with last-year ticks and rolling average together.** Rather than
  creating a parallel chart widget, `ui::month_bars::MonthBars` gains optional `BarKind`,
  clickable/keyboard-navigable month selection (`selected` / `on_select`), and an amber
  `overlay_line` that breaks cleanly across missing points while keeping Spending's own chart
  unchanged. Blue bars, neutral-ink horizontal prior-year ticks, and the amber rolling-average
  line remain visually distinct in both light and dark modes, with the selected bar's value
  label positioned clear of the bar, prior-year tick, and rolling-average dot (for both
  positive and negative net-refund bars), and long horizontally scrolling histories revealing
  the selected latest month automatically.
- **Navigation, return preservation, and responsive layout.** **See trend** links in What
  changed? (category detail and payee header) and Spending (Bills category filter and Payee
  drill, shown only when that subject has bills in the current or prior window) open Trends
  with the current period, scope, and tags and show a blue back link (also bound to Escape)
  that restores the originating view, period, scope, tags, drill, and selection even if filters
  were changed while exploring Trends. **View {n} bills** clears any active budget/Cash flow
  drill while keeping the viewed dates, scope, and tags. On `Layout::wide()` windows
  (≥ 1850 pt), the selected month's bills inspector sits beside the chart and breakdown; on
  smaller windows it stacks beneath the chart and scrolls into view on month selection. Growing
  month bill lists (> 10) and breakdown lists (> 8) virtualize via `El::virtual_rows`.
