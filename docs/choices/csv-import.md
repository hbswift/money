# CSV import screen choices

Small design and implementation choices worth keeping for the CSV import screens (`src/import/`).

- **Staging until Review:** opening **Choose CSV files** or **Match columns** stages source
  accounts and custom column mappings in transient UI state (`PickerState::pending_mappings`,
  staged `creating_account` fields) rather than mutating the book immediately. Cancelling or
  pressing Escape before entering **Review** creates no source accounts, column mappings or
  import drafts in the book.
- **Off-thread reading with privacy-safe logging:** CSV files are read on the store's background
  thread (`Job::ReadCsvFiles` → `Reply::CsvFilesRead`) with a 20 MiB per-file cap. The app log
  records only the file count, never file paths, file names, headers or transaction text.
- **Wide vs compact Transactions review:** below 1850 pt (`!Layout::wide()`), the single-row
  detail card is pinned beneath the virtualized `Table`, matching the approved design; on short
  windows (height < 640 pt, i.e., 860×560 and 1075×700 at the largest text size), the detail
  card combines `Pays debt` and `Tags` onto one row, uses compact spacing with a bounded
  scrollable height, and the sticky footer uses compact controls so it stays on one line with
  zero overlap. On `Layout::wide()` windows (≥ 1850 pt), the detail card moves into a 460 pt
  right-hand inspector beside the table with stacked category/action rows.
- **Merchants scaling:** up to 60 merchant groups, **Merchants** renders inline expandable
  cards inside a scrollable list (matching the approved design). Past 60 groups (such as a
  5,000-row import), it switches to `El::virtual_rows` with a pinned expanded card below so
  rendering stays fast.
- **Compare detail stays focused:** on `PossibleDuplicate` rows, `Pays debt` and `Tags` stay
  hidden until the user chooses `Add separately`, keeping duplicate comparison uncluttered.
- **Transfer group totals:** paired opposite-side transfers in Merchants › Other activity show
  one side's absolute amount (e.g., `$840.00`), never the `$0.00` signed sum of both sides.
