# CSV import screen choices

Small design and implementation choices worth keeping for the CSV import screens (`src/import/`).

- **Per-account layouts & staging until Review:** each `SourceAccount` stores its own
  `AccountLayout` (`Builtin` or `Mapped { signature, mapping }`), rather than a book-wide
  signature map, so two banks sharing the same headings (even with opposite signs) never
  interfere and a saved mapping can be corrected via **Change columns** in the picker preview.
  Opening **Choose CSV files** or **Match columns** stages new accounts (`PendingAccount` with
  `PendingLayout`) and per-file mapping edits in transient picker state rather than mutating
  the book immediately. Cancelling or pressing Escape before entering **Review** creates no
  source accounts, mappings or drafts. Account confirmation uses `AccountStatus`
  (`AutoConfirmed`, `NeedsConfirmation`, `Chosen`): a new account is auto-confirmed only when
  neither the book nor the picker has an account or pending account with that layout, digitless
  files that would share a pending account ask too, row-overlap auto-matching requires at least
  half of the file's rows inside the account's seen date span to match (fewer asks to confirm),
  and Match columns re-suggests once rows are produced unless the person explicitly chose the
  account. Replacing files in the picker applies removals and additions in one step so decisions
  on shared rows survive. Original bank descriptions collapse runs of whitespace when displayed
  while keeping the stored CSV string verbatim.
- **Off-thread reading, request ids & persisted row errors:** CSV files are read on the store's
  background thread (`Job::ReadCsvFiles` → `Reply::CsvFilesRead`) with a 20 MiB per-file cap
  and a monotonic `(request_id, epoch)` pair (`PickerState::pending_read`) so late replies from
  a cancelled picker never fill or close a reopened one. The app log records only the file
  count, never file paths, file names, headers or transaction text. Unreadable-row errors
  (`FileRowError`: line, field, reason — never cell contents) are stored on each `ImportFile`
  in the draft, counting distinct lines per file while keeping every reason in the list.
- **Wide vs compact Transactions review:** below 1850 pt (`!Layout::wide()`), the single-row
  detail card is pinned beneath the virtualized `Table`; on short windows (height < 640 pt,
  i.e. 860×560 and 1075×700 at the largest text size), the card keeps its header and action
  buttons pinned while only the middle fields scroll (so buttons are never clipped), and the
  sticky footer uses small controls to stay on one line. The Transactions table scrolls the
  selected row into view when selection changes and whenever the table's height changes (such as
  when a banner appears or the window resizes). On `Layout::wide()` windows (≥ 1850
  pt), the detail card moves into a 460 pt right-hand inspector beside the table. Every detail
  card (`Transactions`, `Merchants`, wide inspector) uses one label column (`72 pt`) and one
  value column (`Category` with `Remember in {book}`, `Pays debt`, `Tags`).
- **Pays debt scoping:** `Pays debt` is shown for checking or savings rows, rows with a
  suggested debt, or any row carrying an explicit debt decision (even if deleted or archived
  and even when the book has no eligible debts, so the invalid link can always be cleared)—
  ordinary credit card purchases without a debt decision don't ask.
- **Merchants scaling & transfer totals:** up to 60 merchant groups, **Merchants** renders
  inline expandable cards inside a scrollable list. Past 60 groups (such as a 5,000-row
  import), it switches to `El::virtual_rows` (keyed by `(draft.revision, data_revision, ...)`
  so edits at the same row count refresh) with a pinned expanded card below. Transfer groups
  in **Other activity** sum every transfer in the group, counting each paired transfer once.
- **Compare detail, refunds & draft strip:** `PossibleDuplicate` rows keep `Pays debt` and
  `Tags` hidden until the user chooses `Add separately`. Checking/savings deposits offer both
  `Confirm income` and `Add as refund` (a negative bill asking for a category). Spending's
  draft strip recomputes automatically in `App::poll` when `data_revision` or `today` changes.
