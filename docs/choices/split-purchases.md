# Split purchases across expense categories (issue #35)

Choices made when adding split bills so one purchase (or refund) stays a single bill while every
category total, budget, chart, export, and CSV import stays reconciled to the cent.

- **One record, one pure accessor (`src/model/splits.rs`).** `Bill` gains
  `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub splits: Vec<SplitLine>`. An empty
  list is an ordinary bill (written identically to level 2). A split has at least two lines with
  distinct categories, non-zero same-sign amounts (supporting refunds as well as purchases), and
  exact sum equal to `bill.amount`; `bill.category` mirrors `splits[0].category`. Every category
  calculation goes through `Bill::parts()` (zero-allocation iterator yielding one part for an
  ordinary bill or each split line), plus thin helpers built on `parts()` (`is_split`,
  `has_category`, `amount_for_category`, `utility_amount`, `scope_amount`, `visible_amount`).
- **Hand-edited malformed splits never break loading or corrupt totals.** In
  `Bill::normalize_splits()` (run in `Data::normalize()` on load and on `add_bill`/`update_bill`):
  zero-amount lines are dropped; duplicate categories are combined in first-appearance order; if
  any line has the opposite sign, or `bill.amount` is zero, or the lines do not sum to
  `bill.amount` to the cent, `splits` is cleared so the bill falls back cleanly to an ordinary
  bill `(bill.category, bill.amount)`; if combining leaves one line summing to `bill.amount`,
  `bill.category` is updated to that category and `splits` is cleared; otherwise `bill.category`
  is synced to `splits[0].category`. Even before `normalize()`, `Bill::parts()` verifies the
  invariant and falls back to `[(bill.category, bill.amount)]` so totals can never drift. The
  book is never set aside for malformed splits.
- **Format guard at `LEVEL = 3`.** `model::LEVEL` is raised from 2 to 3 without bumping `VERSION`.
  Level 1 and 2 books open unchanged; unsplit bills omit `"splits"` in JSON; level 2 builds open
  a level 3 book with posted splits read-only and show a newer-Money page (`Opened::Newer`) when
  an open CSV import draft contains a split—never setting the book aside or dropping split data.
- **No stacked dialogs.** In the Expenses bill form (`src/expenses/bill_form.rs`), clicking
  **Split** replaces the Category row inline inside the same `FormDialog` (widened from 462 pt to
  504 pt) using the shared `split_editor::editor` widget, rather than stacking a modal on top of
  the bill dialog. In CSV review (`src/import/split_dialog.rs`), the review screen is a full page
  (not a dialog), so **Split** / **Finish split** / **Edit split** opens a `Split purchase` (or
  `Split refund`) modal `FormDialog` matching the mockups.
- **Unfinished splits in CSV review.** CSV review's split dialog offers **Save split** (validates
  and moves the row to `Ready` with status `Split`) and, while unbalanced, **Save unfinished**
  (persists `DraftSplitLine`s into `UserOutcome::Split` in the book's saved draft). Unfinished
  splits stay in `To review` (`Finish split`), explain plainly what is left to assign or fix,
  survive Save draft and reopen (plain and encrypted), and block posting until balanced or
  removed. Splits are single-row only (never offered in bulk, bulk category edits skip split
  rows), never create or update a merchant rule, and past split bills are left out of past-payee
  category suggestions (ordinary bills decide, and a payee with only split bills gets no
  past-payee suggestion). Duplicate detection and re-import handled fingerprints use the
  statement row's whole amount (one statement row, one bill).
- **Combining multiple utility parts in What changed? and Flow.** Under `Scope::All`, utilities
  group together. If a single bill is split across two utility categories (e.g. Water and
  Electricity), `spending_change::push_bill` combines those utility parts into one `ChangeBill`
  under `ChangeGroup::Utilities` (with `bill_total: Some(b.amount)` when a non-utility part also
  exists), avoiding duplicate sibling keys and keeping bill counts accurate; `spending_flow`
  similarly counts that bill once in `FlowKind::Utilities` and once in `total_bills`.
- **CSV export emits one row per matching category part.** Exporting a split bill writes one CSV
  row per category part matching the active scope/category filter so spreadsheet sums by category
  and overall total both agree. When any exported bill is split, the Export CSV dialog states that
  split bills export as one row per category, and shows both bill and row counts (`1 bill (2 rows)`)
  whenever split bills produce more rows than bills. Unsplit bills export unchanged.
- **Category delete.** `Data::category_bill_count` counts bills where `has_category(id)`
  is true, so `category_in_use` and `delete_category` refuse deleting a category referenced on any
  split line.
- **Privacy-safe validation alerts.** `SplitFormError` stores `bill_amount` rather than
  pre-formatted strings and formats at render time via `s.money_fmt()`, so toggling **Hide
  amounts** while an error alert is visible never leaks currency figures.
