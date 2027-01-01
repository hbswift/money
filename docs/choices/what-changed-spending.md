# Explaining what changed spending (issue #24)

Choices made while building Expenses › What changed? without changing the book format
(`model::LEVEL` stays 2).

- **Shared bill selection and window resolution (`model::spending::BillSelection`).**
  `Data::window`, `Data::window_for`, `Data::spending_bundle_for`, and `Data::spending_changes`
  all resolve comparison windows through one `window_with_first` helper, and `BillSelection`
  (utility scope + tag filter via `BillSelection::matches`, `Data::selected_bills`, and
  `Data::selected_total`) gives Spending, What changed?, period date summaries, and upcoming
  spending trends (#37) one shared rule for which bills count without cloning the book.
  `Data::spending_changes` computes the category, payee, and bill breakdown in a single pass
  over `Data::bills` and caches it in `expenses::summary::Caches::changes` keyed by
  `(data_revision, today, choice, scope, tags)`. Growing payee (> 8) and bill (> 10) lists in
  the detail card virtualize via `El::virtual_rows` so books with thousands of bills keep
  frame cost flat.
- **Utilities grouping mirrors Spending.** Under `All spending`, utility categories combine
  into a single **Utilities** row (matching Spending's By category Bars, Flow, and the issue
  #24 mockup); switching to `Utilities only` splits each utility category into its own row.
  Toggling back from `Utilities only` to `All spending` while a utility category is selected
  maps selection onto the combined **Utilities** group so selection never feels lost.
- **Exact cent reconciliation and matched totals.** Headline current and prior totals are the
  sums over `window.this` and `window.last` with both date ranges displayed beneath them (and
  Spending's `period::date_line` + "Which dates are compared?" info tip for non-calendar
  periods, plus the start-date note when a calendar year is clipped to the first tracked
  month). Every bill in either window lands in exactly one category group and one payee
  (grouped via `model::payees::key`), so category differences sum to the overall change to the
  cent and payee differences sum to their category's change to the cent.
- **Percent mode and undefined percentages.** Switching `Amount | Percent` re-ranks by
  percentage magnitude (finite non-zero percentages first, then undefined-percentage changes
  ordered by dollar magnitude, then unchanged rows). Categories or payees with no prior bills
  read `New` (positive) or `New refund` (negative); those whose prior bills netted to `$0.00`
  read `Zero prior`; those whose prior period was a net refund read `Prior refund`; and
  unchanged rows with zero or negative prior read `Unchanged` — each without inventing a
  percent bar on the diverging scale.
- **Toolbar, view row, stacked layout, and selection persistence.** Unlike the simplified
  static mockup, the window keeps Expenses' real `period::picker` beside the title (so
  switching between Spending, Budgets, and What changed? never shifts the toolbar),
  `Categories` and `Add bill` actions, and `All spending / Utilities only` at the trailing
  edge of the fixed view row. In stacked small windows (`page_w < 760 pt`, such as 860×560),
  activating a category scrolls its detail card into view. The selected category, payee, and
  `Amount | Percent` choice live in session-only `expenses::Ui::what_changed`; interacting
  with a category, payee, or bill pins the active category and payee so edits that change rank
  never jump away, while stale selections are pruned after deletes, edits, category utility
  toggles, imports, scope, tag, or period changes.
