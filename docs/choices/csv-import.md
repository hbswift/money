# CSV import screen choices

Small design and implementation choices worth keeping for the CSV import screens (`src/import/`).

- **Staged accounts as the one home for accounts and columns:** each `SourceAccount` stores a
  list of every `AccountLayout` it has had (`layouts: Vec<AccountLayout>`), so mapping an odd
  export (such as a quiet Amex month with no fixed-width marks) never overwrites
  `Builtin(AmexCredit)` and a bank can change its export over time. In the picker,
  `PickerState::accounts` holds one `StagedAccount` per saved account in use and per new
  account; each `StagedFile` points at a `StagedAccountId` and carries no column mapping of its
  own. Editing a new account's name or kind, choosing an account, or confirming makes it the
  user's (`AccountStatus::Chosen`) without ever turning another file from `NeedsConfirmation`
  into confirmed. Match columns writes to the file's staged account only (after re-suggesting
  only that file from its parsed rows so another unconfirmed file on the old staged account
  keeps its own account and column prompts), and Review writes staged accounts to the book.
  When a file's date values unambiguously contradict its account's saved date order, the saved
  mapping is not used and Match columns opens with the Date order control shown and the file's
  own order chosen. Cancelling or pressing Escape before entering Review writes nothing.
  An unfamiliar file whose kind isn't known never auto-matches an account by digits alone, and
  with an Amex account in the book a file carrying Amex's exact `Date,Description,Amount`
  headings asks rather than creating a confirmed new account. Replacing files in the picker
  applies removals and additions in one step so decisions on shared rows survive. Original bank
  descriptions collapse runs of whitespace when displayed while keeping the stored CSV string
  verbatim.
- **Off-thread reading, request ids & persisted row errors:** CSV files are read on the store's
  background thread (`Job::ReadCsvFiles` → `Reply::CsvFilesRead`) with a 20 MiB per-file cap
  and a monotonic `(request_id, epoch)` pair (`PickerState::pending_read`) so late replies from
  a cancelled picker never fill or close a reopened one. A second file drop while the first batch
  is still being read is refused with an inline message so the first read is never lost. The app
  log records only the file count, never file paths, file names, headers or transaction text.
  Unreadable-row errors (`FileRowError`: line, field, reason — never cell contents) are stored
  on each `ImportFile` in the draft, counting distinct lines per file while keeping every reason
  in the list.
- **Review state lifecycle, Undo & tag commits:** `Ui::reset_review` resets all transient
  review state (selection, unapplied category/Remember picks, tags, filters, menus, dialogs) in
  one place whenever a draft is posted or discarded, keeping only the posted-summary banner
  (`Ui::reset_all` clears that too when another book opens). Unapplied category
  (`detail_cat_pick`) and Remember (`detail_remember`) choices live only in the open card and
  clear whenever selection moves or a row's state changes; otherwise the controls reflect the
  row's live state and the draft's pending rules. Typed tag text commits in the single
  selection-change path (`App::set_import_selection`), when closing details
  (`App::close_import_detail`), and in the single review-close path (`App::leave_import_draft`,
  also called by `App::navigate`). Rows with a reversible choice (Add as refund, Add separately,
  Confirm income, or a transfer/duplicate override) show **Undo** (calling `ReviewAction::Restore`),
  also after Skip and Restore.
- **Wide vs compact Transactions & Merchants review:** below 1850 pt (`!Layout::wide()`), the
  single-row detail card is pinned beneath the virtualized `Table`; on short windows (height <
  640 pt, i.e. 860×560 and 1075×700 at the largest text size), multiple review notices combine
  into one compact banner (`import/compact-notices`), the card keeps its header and action
  buttons pinned while only the middle fields scroll (so buttons never run under the footer),
  and the sticky footer uses small controls to stay on one line. The Transactions table scrolls
  the selected row into view when selection changes and whenever the table's height changes. On
  `Layout::wide()` windows (≥ 1850 pt), the detail card moves into a 460 pt right-hand inspector
  beside the table. Every detail card (`Transactions`, `Merchants`, wide inspector) uses one
  label column (`72 pt`) and one value column (`Category` with `Remember in {book}`, `Pays debt`,
  `Tags`). Up to 60 merchant groups, **Merchants** renders inline expandable cards inside a
  scrollable list; past 60 groups (such as a 5,000-row import), it switches to
  `El::virtual_rows` (keyed by `(draft.revision, data_revision, ...)`) with a bounded pinned
  expanded panel whose transaction rows and fields scroll while its actions stay pinned above
  the footer. Transfer groups in **Other activity** sum every transfer in the group, counting
  each paired transfer once.
- **Pays debt scoping, Compare & empty Spending periods:** `Pays debt` is shown for checking or
  savings rows, rows with a suggested debt, or any row carrying an explicit debt decision (even
  if deleted or archived and even when the book has no eligible debts, so the invalid link can
  always be cleared)—ordinary credit card purchases without a debt decision don't ask.
  `PossibleDuplicate` rows keep `Pays debt` and `Tags` hidden until the user chooses `Add
  separately` (which refreshes the category control immediately). Checking/savings deposits
  offer both `Confirm income` and `Add as refund`. Spending shows the **Saved draft** strip and
  **Import CSV** on empty years and empty date ranges (such as January 1) just as when bills are
  present, recomputing the strip automatically in `App::poll` when `data_revision` or `today`
  changes.
