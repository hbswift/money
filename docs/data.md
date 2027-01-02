# How the data rules are implemented

The rules themselves are in [AGENTS.md](../AGENTS.md), under "Data rules".

- `Money` is `i64` cents (`serde`: a plain number). `Money::from_units_f64` is the one way back from
  `f64` (rounds half away from zero). `Money::parse(text, symbol)` accepts `1234.5`, `1,234.50`,
  `$1,234.50`, `-50`, `−$50`, `($50)`, the symbol before or after; it rejects anything else with a
  `ParseMoneyError` whose `Display` is the inline message.
- `Date` wraps `chrono::NaiveDate` (saved as `"YYYY-MM-DD"`); `Date::today()` is the local date and
  only `main` (for `App`'s constructor), the real app's `poll` and `activity.rs` (a key press, or the
  window regaining focus) call it: `App::roll_date`
  moves `app.today` on when the calendar date has changed, so a refresh or a balance recorded
  after midnight goes under the new day (one snapshot per day). Scenes and tests never roll.
- Ids come from `Data::new_id()`, one counter across all record kinds; never reused while a
  record holds it. A file may hold any id up to the top of a `u64`: none is damage.
  `normalize` moves `next_id` past every id in use, saturating at `u64::MAX`; `new_id` counts
  on from `next_id` and, with no room left (`next_id` at the top), hands out the largest id
  no record holds, worked out afresh each call (every caller puts its record in the book
  before asking again). Nothing panics, wraps or hands out an id a record holds.
- Snapshots stay sorted by date, one per date: use `Data::upsert_snapshot` (replaces that date's)
  or `Data::record_balance` (one account; carries the others forward). A snapshot holds one
  balance per account: `normalize` keeps the last of two a hand-edited file gives. `Data::delete_account`
  archives an account with history. `Data::normalize` restores the invariants after loading.
- The data folder is `$MONEY_DATA_DIR` or the platform data folder (`~/Library/Application
  Support/Money/` on macOS); books are `Books/<Name>.json` in it (`books::folder`), Settings
  shows them all. A book's name is its file's name: `model::book::check_name` refuses empty,
  over 40 characters, `/`, `:`, `\`, control characters, a leading dot, and a name another
  book has ignoring case (a Mac's disk ignores case). Its colour (`settings.color`, one of six
  `BookColor`s, read leniently: unknown means blue), its icon (`settings.icon`, one of six
  `BookIcon`s, read the same way: missing or unknown means the book) and currency (`settings.currency_code`
  and `settings.currency_symbol`, one of `model::currency::CURRENCIES`, always set together
  by `Data::set_currency`) are inside it. A file with no code still loads (`Data::currency`
  is then `None`): Settings shows no currency chosen and Refresh prices asks for it.
- **An encrypted book** is one JSON envelope (`money_encrypted`, the KDF settings and salt,
  the colour, the icon, a nonce, the ciphertext, a checksum): see `books/ENCRYPTION.md`. The
  colour and the icon are all that is readable of a locked book (both authenticated, both
  written from the book at every save: `folder::file_bytes` is the one place that seals); an
  envelope with no icon reads as the book. The checksum
  tells damage (the corrupt-file rule) from a wrong password (nothing renamed, said under the
  field). A locked book is never set aside, summarised or written. The Keychain holds the
  book's key, never its password, through `rune::credentials` (`vault.rs`); tests and scenes
  get an in-memory vault (`Vault::memory` / `Vault::scripted`) and can't reach the real one:
  only `main` passes `Vault::system` to `App::start_with`. The store's thread holds this
  session's keys (`keys.rs`) with each book’s last activity and window and knows which book is
  on screen: that one is locked by the app's timer (after saving), every other one by the
  store when its time is up (a shared Rune wake, listing, opening or when the time-to-lock
  is changed: `Job::Expire` carries the setting as it was made, so a shorter time made longer
  again a moment later has still locked them; its Keychain window goes with
  its key, so a longer setting afterwards doesn't open it again). A file this session has known as
  encrypted is never written readable by a save or an export, whatever is at its path; a
  failed write leaves no temp file. An imported encrypted file gets a salt and key of its
  own from the same password (the Keychain's items are named by salt). An imported book,
  encrypted or not, starts with its Prices switch off, whatever the source's was.
- **The format guard**: `VERSION` is 2, so builds from before the guard (which
  know only 1) set a book this build saved aside as "from a newer Money" rather than open it
  and drop what they don't know. `LEVEL` (the file's `level`, 0 in a file from before) goes
  up whenever a build adds something to the file (it is 3: 1 is everything in the file at
  0.1.0, where the count [started again](decisions.md); 2 adds `Data::import` for CSV import:
  source accounts, saved column mappings, merchant rules, handled row identities, and an
  optional open `ImportReview` draft whose `ImportFile`s keep parsed rows plus privacy-safe
  `FileRowError` metadata—line, field and reason, never cell contents; 3 adds optional
  `Bill::files` (receipts, skipped when empty), `Data::subscriptions` (confirmed, archived and
  dismissed recurring charges: bill ids, pauses, end date, linked reminder; skipped when empty),
  `Data::life_events` (dated deposits and withdrawals for Projections, each with its account, amount,
  months and switch; skipped when empty), `Data::forecasts` (saved forecasts: the day, the snapshot's
  date, the scenario's name, the horizon, the inflation rate and each account's name, kind, starting
  balance, rate and monthly amount; skipped when empty), `Data::milestones` (dates marked on net
  worth's history: a name, a date and a note; skipped when empty), `Data::reviewed_months` (a month, its
  note and the day its review was finished; skipped when empty) and optional
  `Bill::splits`—skipped in JSON when empty so unsplit bills serialize unchanged—and
  `UserOutcome::Split` for split rows in a CSV import draft).
  A book whose level is above this build's
  opens read-only (`Data::is_newer`): a line under the toolbar says so with "Export a copy"
  of the file's own bytes (`Job::ExportRaw`), `App::edit` changes a throwaway copy, toolbar
  actions and the menu's add commands are gone, prices can't be refreshed, and nothing is
  written (`write::to_bytes` refuses it, whoever asks). A file of a higher version, or a
  newer level this build can't parse, is `Opened::Newer`: left as it is, never set aside,
  shown as a page of its own ("Open this book in a newer Money to see all its data.") with
  the same copy. Every file written is stamped with this build's version and level; an
  older book becomes this build's at its next save.
- **Books set aside by older builds** (`books::recover`, at every start): a
  `<Name>.json.corrupt-<stamp>` this build can read (a plain book that parses, or an
  encrypted one whose envelope is whole) is put back as `<Name>.json` when nothing has that
  name ("Put Home.json back in Books."); with the name taken it stays where it is, and that
  is said ("Home.json is already in Books. The other file was left where it was."). The
  newest of several is the one considered. A damaged file stays aside.
- **The corrupt-file rule, per book** (`books::folder::open`): a file that can't be parsed or
  has no version is renamed to `<Name>.json.corrupt-<YYYYMMDD-HHMMSS>`
  (never overwritten; no longer a `.json`, so no longer a book) and the app says so and opens
  another book. One that can't be read or renamed is left alone and not opened. Listing never
  changes a file: an unreadable book shows "Unavailable" and contributes nothing to the total.
  **A book is parsed straight from its bytes into `Data`** (`folder::parse`), never through a
  `serde_json::Value` (that took three times as long: about 4.6 ms against 15 for ten
  years of a heavy user's data, and several times the book's size in memory).
  A valid version 2 plain book at or below this build's level is parsed in a single pass
  (`sniff::deserialize_current`) that observes top-level keys alongside `serde_ignored`
  (raising an older level to this build's, as `plain` does). Anything unusual—an encrypted
  file, an older or newer version, a newer level, a missing section, an unknown field, or a
  parse error—falls back to `books::sniff::top` (which reads the top level first, building nothing,
  and checks every value as a `Value` would via `sniff::Checked`: text that is UTF-8 with no
  lone surrogate, numbers that fit, nesting no deeper than serde_json goes) and then `plain`,
  giving the same errors and keeping the rules that come before the contents: a newer version
  is "newer" whatever is in it, a file with no version is damaged or not Money's by its
  sections, an encrypted file is told from a plain one. `serde_ignored` reports unfamiliar
  fields even within records before defaults can silently replace data. Version 2 rejects
  those fields and levelled books require the six core sections. Version 1 accepts its old
  extensions. Newer levels stay read-only and a higher version stays untouched. Never expose
  field contents in errors or logs.
- Writes use a private file beside the book (`.<file>.<pid>-<n>.tmp`, created exclusively),
  fsync and read-back (and once a name is published by a rename, an exchange, a hard link or
  a new file, its folder is synced too: `write::sync_dir_of`, for books, exports, moves, the
  history's copies and its catalog; a folder sync that fails after the file is in place is
  logged by the store's thread, never reported as a failed save), including decryption and comparison with the intended document.
  `books::revision` tracks the device, inode and SHA-256 digest read on open or last written.
  Listing the folder never refreshes that baseline. History gets the checked bytes.
  Open a regular file in Books. A symbolic link to a book is refused so that a save
  can't replace the link or follow it to an unexpected file.
  An atomic exchange keeps the displaced file until its identity and bytes have also
  been checked. A mismatch rolls back. A volume without exchange support fails safely.
  New books use a hard link or exclusive rename. Recovery copies must be outside Books
  and the local history. On volumes lacking both operations, an external copy uses
  exclusive creation and a second read-back. An interrupted direct write may leave an
  incomplete external copy. Startup sweeps ordinary temp files and flags interrupted
  `.exchange` files for inspection because they may hold the only copy of outside edits.
  Tests can force writes to fail with a directory at `<file>.tmp`.
- **One writer** (`books::single`): `main` takes `std::fs::File::try_lock` on
  `<data folder>/.money.lock` before reading anything and holds it until the process ends;
  a second copy shows the native alert "Money is already open" / "Use the other Money
  window to open your books." (OK) and quits. An I/O error taking the lock opens the folder
  read-only. The store refuses writes, including history maintenance. Startup skips
  migration, cleanup and moving damaged books. The usual Mac log records the lock
  error. A log redirected inside the folder stays in memory.
- **Backups** (`backups::history`, `backups::extra`, on the store's thread): see Backups in the
  [spec](spec/books.md). `<data folder>/Backups/<book folder>/<YYYY-MM-DD HHMMSS>/<Name>.json`, each
  copy the book's file byte for byte (encrypted as it was that day, or readable), with
  `Backups/catalog.json` (this Mac's, never in a book): which folder is which book (names
  compared ignoring case; a renamed book's folder is renamed with it; a new book with a
  deleted one's name gets a folder of its own, `Cabin 2`), each book's colour and icon,
  when a book was deleted, the extra folder (`path`, `since`, `last_ok`, `failure`,
  `pending`) and every extra folder ever used. A catalog that can't be parsed is set aside
  and made again from the folders: only a folder holding copies in Money's own shape is
  taken as a history, named from its newest copy (a renamed book keeps its history), and it
  counts as deleted that day only when Books could be read and has no such book; the notice
  strip says once that the list was made again and that an extra folder must be chosen
  again (`backups::actions::REBUILT`). **What Money removes** (expiry, pruning, readable
  copies after a password): only a copy it identifies (`<one plain folder>/<stamp>/<file>.json`,
  `history::plain_copy`), then that copy's folder and the book's only when empty; a
  catalog's folder names are checked to be one plain path component inside Backups
  (`plain_folder`), so a damaged catalog naming `Books`, `..` or a path removes nothing. A
  book's newest copy is always kept, however old (`model::retention`). Inside
  `revision::replace`, the backup and catalog are staged and synced after read-back.
  The daily copy and extra-folder queue become visible only after checking both files
  exchanged. A failed replacement rolls them back. Pruning waits for success.
  If the copy can't be kept the save fails with "Money couldn’t keep a backup of
  {book}. Check free space and try
  saving again." (or, when the Backups folder can't be written, "…it can’t write to its
  Backups folder. Check the folder’s permissions and try saving again.") and the book's
  file is untouched. Ordinary saves can still keep a copy without the catalog. If the
  catalog can't be read, setting a password on a plain book must stop before making a
  readable copy in what may be a deleted book's folder.
  **At quit the owner's edits outrank the history**: a save that
  fails only because the copy can't be kept is written anyway (read back as always), the
  log says so, and the next launch's notice says the version it replaced wasn't kept
  (`Store::flush_quitting`, `view_prefs::unkept_words`). The extra folder is probed and
  written by a thread of its own (`extra::run`, answers back through the store's queue,
  `Msg::Folder`): no save or job waits on a slow or hung mount, and listing the history
  never probes a folder it merely remembers. Copies waiting for it follow a rename; one
  that can't be read stays waiting, one gone from this Mac is dropped. Temp files a crash
  left in the history are swept at start (not in the extra folder: another Mac may write
  there). The copy's time is the vault's clock in local time (`Worker::local_now`), so
  tests move it.
- **Receipts** (`books::receipts`, `books::receipt_change`, `backups::receipts`, `store_receipts.rs`;
  the design, with every crash point, is in [receipts](choices/receipts.md)): a book's files are in
  `Books/<Name> Receipts/`, one folder per book, each `<32 random hex digits>.<pdf|png|jpg|heic>`,
  or `.enc` under its own key in a book with a password ([encryption](../src/books/ENCRYPTION.md)).
  `Bill::files` has each one's id, name, kind, size, date added, SHA-256, digits and key; only
  `Attachment::stored_name` makes a path from it, and only for a name of that shape. A file is written,
  synced and read back before the book that lists it is saved. After every save the store
  compares what the book listed before with what it lists now (`Worker::files_saved`) and takes the
  difference out of the folder, once the history holds what its copies may need: every file but one
  written since the newest copy (`Worker::files`). Not knowing what a book lists, or which copies
  there are, removes and marks nothing. An unlisted file is left alone and counted in the log; a
  readable one in a book with a password goes as a removed one does. The history keeps files once in `Backups/<Book>/Receipts/`,
  hard-linked where it can be, marked `.removed-<when>` once no longer listed (and unmarked if listed again; a readable one of a
  protected book as its encrypted twin, `receipts::twin_of`), and
  removed when no copy made by then is left. `Backups/catalog.json` remembers which ones the extra
  folder has (`extra.receipts`). Startup finishes a rename
  (`Books/.renaming.json`) or a password change (`.changing.json` in the folder, which names both book files by SHA-256) a crash
  cut short; an undecided one waits until the book is opened (`receipt_change::settle`).
- **Migration** (`books::migrate`, run in `main` before the event loop): `money.json` from before
  books is parsed (unparseable: the corrupt-file rule, no book made); its exact bytes are
  written as a new `Books/Home.json` (`Home 2.json`… if Home exists with other contents; reused
  as is if it holds the same bytes, which is a move cut short), read back and compared, and only
  then is `money.json` renamed to `money.json.before-books` (kept). At every point either
  `money.json` is untouched or a verified copy exists, and the next launch finishes the job.
  If that last rename fails, `Books/.money-json-moved` records the old file's fingerprint, so
  later launches only retry the rename and never copy the same file in again as "Home 2".
- **Trash** (`books::trash`): on macOS `-[NSFileManager trashItemAtURL:resultingItemURL:
  error:]` called from the app's own process through `objc2-foundation`'s safe binding
  (Finder's Move to Trash, Put Back works; no permission is needed for the app's own file);
  on Linux the freedesktop Trash; in tests `Trash::Folder(dir)`. Always a rename/move, never
  a delete, and no delete fallback. **Whether it worked is what is true on disk afterwards,
  not what the call said**: a file gone from its place was moved (the first Mac build's
  `osascript` moved it and then reported a failure, so a delete that had happened was called
  failed and the book stayed listed), one still there wasn't, and the user is told. What the
  call answered goes in the log either way.
- **Import** (`books::folder::inspect`, `import`, `import_name`): the file is read and
  summarised before anything is created (accounts, snapshots and their range, bills, net
  worth, last saved, its colour and icon); `ReadError` says "This isn't a Money file" /
  "Money couldn't read this file" / "This file is from a newer Money" (what was wrong with
  its JSON is said in fixed words with the place in the file, `crypt::json_fault`, for a
  book and for an encrypted file's readable part alike: never serde's own message, which
  quotes the value it didn't expect, and these words reach the log). The book's name is
  the file's (`model::book::name_from_file`: as it is when that can be a book's name, else
  the nearest that can: slashes and colons to spaces, leading dots gone, cut at 40,
  "Imported book" for nothing), numbered on when a book has it (`numbered_name`: "Home 2",
  and a taken "Home 2" goes to "Home 3"). The import re-reads the source and writes a new
  book that keeps the file's own colour and icon; if a book took the name in the meantime
  the store counts on rather than fail, and never writes over a book. The source is never
  changed. A file that was encrypted when its preview was shown and isn't when Import is
  pressed is refused (the preview promised a book that keeps its password): the import is
  sent with the password that opened the preview (`ImportBook::opened_with`), whatever is in
  the field by then, and a file chosen again starts with nothing typed for it. The preview
  goes when the open book locks: it may show what an encrypted file holds; a file picked
  after the lock (the Open dialog was still up) opens none. An export (Settings › Export a copy) is refused inside the Books folder,
  writes through a temp file with a name of its own (`folder::export`: the destination
  folder isn't Money's), and only ever writes the book it was started from
  (`books.epoch`).
- **Tax tables** (`model::tax_tables`; nothing fetched by the app; a book holds only each
  person's filing status and state, `Person::filing` and `Person::state`, which Pay reads
  them with).
  `federal(year, Filing)` gives a year's schedule and standard deduction; `state(year, "CA")`
  gives `StateTax::Wages(table)`, `StateTax::NoWageTax { capital_gains }` (nine states;
  Washington's capital gains table is kept apart from wages) or `Err(Unavailable::
  NotPublished { latest })` / `NotBundled` / `UnknownState`; `Schedule::tax(taxable)` is the
  tax in cents, summed exactly (rates are parts per million) and rounded once, half away
  from zero. A state's standard deduction and exemptions are `Allowance::Deduction`,
  `Credit` (taken off the tax, not the income) or `None`. Sources, recorded in each file
  with URL, day fetched and SHA-256: **federal** from PolicyEngine-US's parameter files
  (AGPL-3.0; only the statutory figures, in our format), every figure checked in
  `spot_tests.rs` against Form 1040-ES (2025, 2026), Rev. Proc. 2025-32 (2025's standard
  deduction, which the 2025 form prints at its pre-OBBBA amount) and Rev. Proc. 2026-35
  (2027); **states** from the Tax Foundation's yearly spreadsheet (CC BY-NC 4.0:
  attribution, non-commercial only), which is *as of 1 January*, so a state that indexes
  later in the year carries the year before's brackets (California and Idaho, checked
  against their own schedules) and mid-year laws are missing; what was found is in each
  year's `caveats` (`tax_tables::caveats`). The sheet's footnotes are kept verbatim per
  state and not computed: local taxes, credits, phase-outs, recapture, payroll taxes.
  **Yearly:** add the year to `FEDERAL_YEARS` and the new spreadsheet to `STATE_SOURCES` in
  the script (or try one with `--state 2027=URL`), run it, read the diff, and add the new
  year's figures to `spot_tests.rs` from the primary documents. The script stops at
  anything it doesn't recognise (a moved column, a new kind of cell, a year without a value
  of its own) rather than guess. A workbook's sheet must be named for the year; a lone
  sheet with another name is taken only for a year listed in `UNNAMED_SHEET` (2025's is
  "Sheet1"), so last year's file can't be published as this year's. `--check` writes
  nothing, the download cache included, and fails if the files would change; an unchanged
  source keeps its "fetched" day, so a rerun gives no diff.
- **Updates** (`src/updates/`) keep nothing in the data folder. `updates.json`, beside
  `prefs.json` in `~/Library/Application Support/local.money.app/`, holds the highest release
  sequence seen, which stops an older release being offered as new. If that file is ever damaged,
  every check fails as if GitHub couldn't be reached, and the log says `corrupt updater store`:
  quit Money and delete it. A download is unpacked and
  verified in `~/Library/Caches/local.money.app/Updates/` (or beside Money when it is on another
  disk) and stays there until it is installed or replaced. `prefs.json` has `installing` from the
  quit that installs until the next launch has compared it with its own version.
- **The log** (`src/log.rs`): `Money.log` in `~/Library/Logs/Money/` (`$MONEY_DATA_DIR/Logs/`
  when that is set; `$XDG_STATE_HOME/Money/` or `~/.local/state/Money/` on Linux), one line
  per event with a local timestamp to the millisecond, set aside as `Money.1.log` at 1 MB
  (two files at most). Written by a thread of the log's own; `Log::line` only formats and
  hands over, and a log that can't be written is dropped without a word. The newest 400
  lines (with the tail of the file from before this launch) are kept in memory for "Copy
  log". In it: the app starting (version, system, appearance, text size, data
  folder, what opened), every store job and its outcome with the full error text, saves
  that fail (once each) and recover, the Trash call's raw answer and whether the file was
  still in place, every Keychain and Touch ID call and what it answered (with
  LocalAuthentication's code and words), price refreshes (how many asked of which service,
  answered, repriced, and each kind of failure), file choosers and Finder reveals that
  failed, a panic. **Never in it:** passwords, keys, salts, what a Keychain item holds,
  amounts, balances, account names, ticker symbols, payees or notes. Book names and file
  paths are. Only `main` makes a `Log::file`, and only for a real window: scenes have
  `Log::off`, tests `Log::memory` (through the store's vault, which carries the log to the
  store's thread).
- **Bank CSV import parsing** (`model::csv_import`, pure model code):
  - *Reader (`reader.rs`):* hand-written RFC 4180 reader accepting UTF-8 with or without a BOM
    (non-UTF-8 or NUL bytes fail the whole file), LF or CRLF, optional missing final newline,
    quoted fields with doubled quotes, commas and line breaks inside quotes (preserving 1-based
    physical line numbers for subsequent rows), and skipping blank lines. Files whose first
    non-blank record already holds both a valid calendar date and a valid amount (in distinct
    fields) are refused with `CsvReadError::NoHeadingRow`. Unterminated or malformed quotes fail
    with the line number; files over `MAX_ROWS` (50,000 data rows) fail rather than truncating.
  - *Amounts, dates and errors (`parse.rs`):* every parsed amount is `Money` cents with one
    internal sign — positive is money out, negative is money in. Amount parsing wraps
    `Money::parse` and adds bank-CSV strictness: rejects control characters, trailing bare
    decimal points (`12.`), `$` when the book's currency doesn't use `$`, more than two decimal
    places, bad comma grouping, and values outside `±MAX_CENTS`. Separate money-out/money-in
    columns require non-negative amounts and reject rows where both columns are non-zero. Dates
    must be real calendar dates in `1900..=today` (later than `today` or absurd dates are row
    errors). Surplus fields are accepted only when every surplus field is blank (for Chase
    checking's trailing comma); any other surplus or missing field is a row error. Every row
    error is collected with file, line, field and plain reason (`rows.len() + error_rows ==
    total_rows`; no silent drops, no raw transaction values in error text).
  - *Verified formats (checked against real downloads, December 2026):* **Chase credit card**
    (`Transaction Date,Post Date,Description,Category,Type,Amount,Memo`; uses `Transaction Date`,
    `Sale` negative, `Payment` positive), **Chase checking** (`Details,Posting
    Date,Description,Amount,Type,Balance,Check or Slip #`; 8 fields under 7 headings with an
    empty trailing field, money out negative, fixed-width 17/11/16 ACH descriptions before
    `WEB ID:`/`PPD ID:`), and **American Express** (`Date,Description,Amount`; charges positive,
    refunds and payments negative, fixed-width 20/20/2 merchant/city/state or free text,
    possible missing final newline; recognised as Amex only when **more than half** of the file's
    rows carry an Amex mark — a negative `... PAYMENT - THANK YOU` line, 20/20/2 fixed width with
    real padding where merchant or city ends in two or more spaces or the merchant fills all 20
    characters, or free text ending in two spaces and a US state — its dates read as
    month/day/year, it has either a negative Amex payment line or at least as many positive
    charges as negative credits among the other rows, and its file name does not say checking or
    savings (`detect_layout_for_file`), so other banks using `Date,Description,Amount` go through
    Match columns instead of being read with the wrong sign).
  - *Unverified or unbuilt:* **Chase credit refunds** (`Type = Return` was not present in a
    real download, so any raw positive non-payment on Chase credit is treated as a refund);
    **pending rows** (none of the real downloads marked any, so not handled); **Capital One,
    savings accounts and all other layouts** (go through Match columns with a plain serializable
    `ColumnMapping` keyed by a deterministic `LayoutSignature` from normalized headings,
    suggested from common heading names — defaulting single signed amount columns to charges
    negative for checking and savings — with date-order inference that flags ambiguous values).
  - *Payee tidying and file names (`payee.rs`, `filename.rs`):* fixed-width padding and obvious
    trailing store numbers (`#014`) or long/zero-padded digit runs (including glued 4+ digit
    suffixes) are trimmed conservatively while keeping check/card/account numbers and preserving
    `original_description` verbatim (refunds also trim a trailing `RETURN` / `REFUND` word so
    they group with the merchant's purchases); file-name hints extract last four digits and
    account kind when unambiguous without mistaking dates or standalone years for account
    numbers.
  - *Review and matching (`types.rs`, `state.rs`, `categories.rs`, `transfers.rs`, `matching.rs`,
    `recompute.rs`, `review.rs`, `preview.rs`, `actions.rs`, `actions_edit.rs`):* each file
    belongs to a `SourceAccount` (separate from Net worth accounts), which remembers a list of
    every `AccountLayout` it has had (`layouts: Vec<AccountLayout>`, holding built-in formats
    and per-signature `Mapped { signature, mapping }` entries without overwriting one another).
    Source accounts are suggested from evidence in strict order: (1) confident last-four digits
    match — same digits **and** same kind (for a file detected as Amex, only a saved account with
    `Builtin(AmexCredit)` auto-matches; never a different kind), or same digits and an exact
    remembered layout when an unfamiliar file's kind isn't known, (2) rows overlapping
    previously handled rows **or** the open draft (parsing unfamiliar tables with each compatible
    account's usable mapping, skipping any mapping whose saved date order the file contradicts;
    auto-matches only when exactly one account shares rows and its overlap is strong — including
    having `Builtin(AmexCredit)` for an Amex-detected file — while multiple overlapping accounts
    suggest the one with the most hits via `NeedsConfirmation`, or `Ambiguous` on a tie),
    (3) same last-four digits when an unfamiliar file's kind isn't known or a file detected as
    Amex matches a saved non-Amex account's digits (always asks), and (4) same layout (including
    Amex's `Date,Description,Amount` headings matching whichever of the layout or file is
    unfamiliar, as well as non-Amex accounts with their own columns for those headings; always
    asks for confirmation). Row identity is
    `(source_account, date, amount, description with whitespace collapsed)` plus occurrence
    count: identical rows in one file all count, overlapping files of the same account take the
    larger count per identity (not the sum), and against previously handled rows (`HandledRow`,
    kept even after its bill is edited or deleted) the first `N` occurrences skip as
    `AlreadyImported`. Unreadable-row counts (`ImportFile::error_row_count`) count distinct lines
    per file while keeping every field reason in the error list. Evaluation follows strict
    precedence: handled before, zero amount, transfer or card payment, possible duplicate of an
    existing bill, deposit on checking/savings, then category and Pays-debt suggestions. Transfer
    pairs match opposite directions of equal cent amount across different source accounts within
    5 days when neither side has an explicit user decision (`decision.action.is_none()`), neither
    is a statement `Purchase`, `Refund`, `Check`, or payment service (Venmo, PayPal, Zelle, Cash
    App), a money-out row on a credit card is never a transfer unless statement-marked, and at
    least one side is `CardPayment` or `Transfer` (both-marked pairs win first, then nearest
    date, one-to-one); clear unpaired card payments skip one-sided, while PayPal, Venmo, Zelle,
    Cash App, brokerages, lenders, checks and unpaired bank transfers stay in review. Possible
    bill duplicates match exact cents within 5 days (indexed by amount and date); every row
    receives all unclaimed eligible bills in the window ranked by payee similarity then nearest
    date, and claiming a bill on one row removes it from the others on recompute. Bills created
    by an earlier import are excluded unless their handled row is missing from a covering file of
    that account (the bank changed the row), and existing `UseExistingBill` /
    `UseExistingReceipt` / `UseScheduledIncome` choices are checked against those same exclusions
    on every recompute, returning to To review if a later file brings back the original row.
    Deposits on checking/savings compare against all unclaimed receipts, held schedule matches
    and upcoming/unsettled scheduled payments within 5 days (explicit `UseExistingReceipt`
    choices lock first; whenever a deposit is settled against an existing receipt — chosen,
    created by posting, or relied on when a held schedule settles with `KeepOne` — the handled
    row stores that receipt's id (`HandledOutcome::Receipt` or `HandledOutcome::ExistingReceipt`),
    reserving `HandledOutcome::ScheduledIncome` strictly for slots the schedule hasn't recorded
    yet; `excluded_imported_income` counts handled receipts and scheduled slots of one row
    identity together under the coverage rule and also excludes any receipt carrying an excluded
    slot's `scheduled_origin`, and a held schedule settling via `KeepOne` applies the same
    exclusions before locking the receipt it relies on);
    credit-card inflows are always refunds, never income, and checking/savings inflows
    can also be added as a refund (negative bill). Category suggestions try an active saved
    `MerchantRule` (pending rules apply only to future imports, never to other rows in the
    current draft), then a consistent past payee category (split bills are left out so one split
    trip never creates a conflict, and checks and payment services — Venmo, PayPal, Zelle, Cash
    App followed by nothing or any non-alphanumeric character such as `*` — never inherit
    history; conflicts among ordinary bills stop in To review), then mapped active bank categories
    (Chase's `Gas` maps to `Transport`, never the `Gas` utility; vague categories stay in review;
    `Food & Drink` maps only with an active Dining-like category). If every past bill of a payee
    pays the same still-payable debt, that debt is suggested alongside the category and can be
    cleared by the person. User decisions live apart from Money's computed state so recomputing
    keeps valid decisions and flags invalidated ones via `ToReview { reason, changed }`; skipping
    preserves the prior decision in `RowDecision::before_skip` so `Restore` brings it back, and
    `Restore` on a non-skipped row with an override (Add as refund, Add separately, Confirm
    income, or transfer override) returns it to its original state; replacing files applies
    removals and additions in one step so shared rows keep their decisions; setting a category
    without Remember leaves pending rules intact; bulk Skip and bulk category apply only to
    eligible rows and never dismiss duplicates; finishing an import is allowed once nothing is To
    review and at least one row is new (not already imported or zero-amount); tags (never on
    income or rules) and `Pays debt` (active payable debts only) validate against the book.
  - *Saved book state and posting (`book.rs`, `post.rs`, `src/import/`):* one `Data::import`
    field (`ImportData`, omitted from JSON when empty so untouched books save identically apart
    from `level: 2`) holds `source_accounts` (allocated via `Data::new_id`, each carrying its
    `layouts: Vec<AccountLayout>`), `rules`, `handled` (flat `HandledRow` records indexed on
    demand via `HandledIndex` without string clones), and the one open `draft`
    (`Option<ImportReview>`). A draft saves each file's `ParsedRow` once in `files` and only
    `(id, file, row_index, decision)` per row; computed `state`, `debt`, `source_account`,
    `occurrence`, `revision`, and overlap counts are skipped in JSON and rebuilt on open
    (`Data::normalize` + `App::open_book`'s non-dirtying recompute). `Data::normalize` never
    drops draft decisions over dangling links (deleted/archived categories, bills, debts,
    receipts, or schedules); `Data::rename_tag` and `Data::delete_tag` also update draft tags
    while `Data::tags` and `Data::tag_total` never count drafts. Posting
    (`Data::post_import_draft` through `App::post_import_draft`, taking a `PostConfirmation`
    built by `Data::import_post_confirmation` / `App::import_post_confirmation`) runs in one
    `App::edit`, re-checking against the current book, verifying the freshly recomputed
    `PostingPreview` still matches what the user confirmed (`PostResult::PreviewChanged`
    otherwise) and verifying the Saved vs grew `LinkChange`s the person agreed to
    (`Data::import_link_changes` / `App::import_link_changes`, computed once without cloning
    the book) plus validating every bill, refund, tag, debt link, receipt, and held schedule
    match before mutating anything; on any book change, preview change, or unagreed link change
    it leaves the book untouched and returns `NeedsReview`, `PreviewChanged`, or
    `NeedsLinkAgreement`. On success it applies bills, refunds, agreed Saved vs grew `paid_in`
    link replacements (and clears open Money in and out drafts for replaced pairs), receipts,
    held schedule settlements via `Data::resolve_pending_match` (`KeepOne` when an eligible
    unlocked same-date/source/amount receipt already exists, `RecordBoth` otherwise, counted in
    both `PostingPreview` and `PostOutcome`, while upcoming schedules are left to record
    themselves once), accepted rules, and handled rows (replacing an existing occurrence in place
    when a previously handled row is added back so the handled count per identity always equals
    the distinct statement rows seen), while removing the draft and never touching Net worth
    snapshots.
- A new file holds the 13 default categories and the three default scenarios (each with a
  `ScenarioPreset`, which supplies rates for accounts the user hasn't configured:
  `Scenario::assumption(&account)`). Rates are basis points (`annual_rate_bp: 725` = 7.25%).
