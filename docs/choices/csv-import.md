# CSV import screen choices

Small design and implementation choices worth keeping for the CSV import screens (`src/import/`).

- **Staging & shared new accounts until Review:** opening **Choose CSV files** or **Match
  columns** stages custom column mappings (`PickerState::pending_mappings`) and new source
  accounts (`PickerState::pending_accounts`) in transient picker state rather than mutating the
  book immediately. Cancelling or pressing Escape before entering **Review** creates no source
  accounts, mappings or drafts. Multiple files in one picker with the same kind, layout and
  last four digits (or none) share one proposed `PendingAccount` so overlaps collapse cleanly,
  and every new file shows its account control so the person can switch accounts, join another
  file's pending account, or split off a separate new account. Accounts whose known last-four
  digits differ from the file's are never suggested; layout-only matches without digits or
  overlapping rows pre-fill the account and ask for explicit confirmation.
- **Off-thread reading & persisted row errors:** CSV files are read on the store's background
  thread (`Job::ReadCsvFiles` → `Reply::CsvFilesRead`) with a 20 MiB per-file cap. The app log
  records only the file count, never file paths, file names, headers or transaction text.
  Unreadable-row errors (`FileRowError`: line, field, reason — never cell contents) are stored
  on each `ImportFile` in the draft so the banner, `View errors` list, and posting summary note
  survive quit/reopen and clear automatically when the file is removed.
- **Wide vs compact Transactions review:** below 1850 pt (`!Layout::wide()`), the single-row
  detail card is pinned beneath the virtualized `Table`; on short windows (height < 640 pt,
  i.e. 860×560 and 1075×700 at the largest text size), the card keeps its header and action
  buttons pinned while only the middle fields scroll (so buttons are never clipped), and the
  sticky footer uses small controls to stay on one line. On `Layout::wide()` windows (≥ 1850
  pt), the detail card moves into a 460 pt right-hand inspector beside the table. Every detail
  card (`Transactions`, `Merchants`, wide inspector) uses one label column (`72 pt`) and one
  value column (`Category` with `Remember in {book}`, `Pays debt`, `Tags`).
- **Pays debt scoping:** `Pays debt` is shown only for checking or savings rows, or rows that
  already have or are suggested a debt—ordinary credit card purchases don't ask.
- **Merchants scaling:** up to 60 merchant groups, **Merchants** renders inline expandable
  cards inside a scrollable list. Past 60 groups (such as a 5,000-row import), it switches to
  `El::virtual_rows` with a pinned expanded card below.
- **Compare detail & transfer totals:** `PossibleDuplicate` rows keep `Pays debt` and `Tags`
  hidden until the user chooses `Add separately`. Paired opposite-side transfers in Merchants ›
  Other activity display one side's absolute amount (e.g. `$840.00`), never the `$0.00` signed
  sum.
