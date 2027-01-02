# Architecture

The module map, `App`, and what a screen is made of.

One crate. Modules are split by feature so several engineers can work at once without touching the
same files. **Stay inside the files your task owns.** If you must change a shared file, make the
smallest additive change and say so in your final report.

```
src/main.rs            mods, spec() (AppSpec), rune_app() / rune_app_for(text size, appearance)
                       (chrome, menus, quit hook), start_log(), main
src/app.rs             App, Route, Scene; edit/poll/flush save plumbing          (shared)
src/shell.rs           window: switcher + nav sidebar, toolbar, notice, route → screen, keys
                       (or the first-launch screen when there's no book)        (shared)
src/menu.rs            menu bar items + shortcuts from one COMMANDS table       (shared)
src/privacy.rs         privacy mode: `App::money_fmt()`, `toggle_hide_amounts`, scenes,
                       tests (`privacy_tests.rs`, `privacy_leak_tests.rs`)
src/instant.rs         switching is instant: what is shown (`Shown`), `switching` / `App::land_switch`
                       for every handler that may switch, `App::unlanded` (main's poll counts
                       a switch a handler left to it; tests keep it 0), and
                       `PickNow::on_pick_now` for every SegmentedControl (tests in
                       `instant_tests.rs` and `instant_more_tests.rs`)
src/back.rs            Escape goes back: the one place that decides what a press undoes
                       (`App::back_step`, a `Step`) and does it with the chip's or back button's
                       own method; called by shell::on_key
src/goto.rs            Go to (⌘K): the palette, its one table of places (`PLACES`), ranking
src/view_prefs.rs      window/screen/sidebar/book/projection choices kept between launches, and
                       this Mac's settings (time-to-lock, appearance, text size, hide_amounts)
src/log.rs             the log file: Log (off / memory / file, written by a thread of its own,
                       capped at 1 MB with one older file), where it goes, what never goes in it
src/store.rs           data folder; the one background thread: saves + every book job (shared)
src/store_secure.rs    that thread's part for encrypted books: open, write, set a password
src/store_messages.rs  what the UI asks that thread (`Job`) and what it answers (`Reply`)
src/store_jobs.rs      that thread's book jobs: what each `Job` does and answers
src/store_receipts.rs  that thread's part for receipts: which files each book lists, the jobs about them
src/store_words.rs     what each `Job` and `Reply` is called in the log (never a secret)
src/store_backups.rs   that thread's part for backups: the copy kept before a save replaces a
                       book, the extra folder, the backup jobs
src/books/             books: one file each in <data folder>/Books
  folder.rs            list/read/parse/create/rename, corrupt-file rule, a newer book (sync)
  write.rs             writing: a temp file of this process's own, read back and compared before
                       it replaces anything, never a newer Money's book; export; sweeping temps
  single.rs            one copy of the app per data folder (a lock beside Books)
  recover.rs           putting back the books an older Money set aside as "from a newer Money"
  guard.rs             a newer Money's book: the read-only line, the unreadable page, Export a
                       copy of the file's own bytes
  sniff.rs             one pass over a file's top level (JSON? an object? an encrypted book? which
                       version? any of Money's sections?), before a book is parsed
  import.rs            reading a file offered for import, the name its book gets, copying it in
                       (numbering on if the name was taken meanwhile; re-exported by folder)
  migrate.rs           money.json → Books/Home.json, and startup (which book opens)
  trash.rs             moving a deleted book to the Trash (macOS: NSFileManager in-process;
                       freedesktop; a test folder), judged by what is on disk afterwards
  ENCRYPTION.md        how a book with a password is encrypted, and what is kept in the Keychain
  crypt.rs             the encrypted envelope: Lock (key + salt + cost), seal, Envelope::open;
                       the colour and the icon readable (and authenticated) beside the ciphertext
  keys.rs              Keys: this session's keys by file, each with its last activity and window,
                       which book is on screen; which files are known as encrypted
  vault.rs             Vault (the Keychain, Touch ID and the store’s log), Presence (a fingerprint)
  window.rs            LockAfter, Security and WindowGuard (per-book deadlines and revocation)
  touch_id.rs          LocalAuthentication's LAContext: can a fingerprint be asked for, and
                       asking (one of the crate's two modules with `unsafe`, macOS only)
  lock.rs              the lock screen, set/change/remove password, the one-time Touch ID offer
                       and its switch
  inactivity.rs        per-book timers, Lock now and the system lock and sleep hooks
  actions.rs           App methods: switch, new, import, rename, delete, export
  replies.rs           `App::handle_reply`: what happens when the store answers
  switcher.rs          the switcher (sidebar / toolbar) and its menu
  new_book.rs, manage.rs, forms.rs   New book (empty books only), Rename, Delete dialogs and
                       their drafts; the optional password typed twice
  import_dialog.rs     Import a Money file: the file chooser, then one preview and one button
  first_launch.rs, note.rs           first launch (a name, colour, icon, optional password);
                       the one-time note after migrating
  chooser.rs           Open / Save dialogs (Rune's, or osascript where Rune has none)
  scenes.rs            Home/Nora/Theo scenes (demo Nora and Theo data)
  receipts.rs          a book's receipts folder: one stored file at a time, finding files for an import,
                       copying them out, following a rename
  strays.rs            readable receipts under names that aren't a stored file's own (an export's `… 2`,
                       Finder's duplicates, one put under an encrypted file's name)
  receipt_change.rs    a book's receipts written again when a password is set or removed, and what a
                       crash in the middle leaves for the next start
src/testutil.rs        test helpers: TempDir, headless runtime, a11y-tree queries, focused_key
src/first_run_tests.rs a new user's first month end to end, quit and reopened
src/robustness_tests.rs extreme documents, future files, unwritable folders
src/keyboard_tests.rs  Tab order, dialog focus, accessible names
src/wide_columns_tests.rs  large windows: no text over its neighbour, cut or clipped
src/perf_tests.rs      timings with ten years of data (ignored; --profile perf)
src/model/             pure domain code, no Rune imports, fully unit-tested
  mod.rs               Data (the saved document), Settings, VERSION, normalize, new_id
  ids.rs               AccountId, SnapshotId, CategoryId, BillId, ScenarioId, HoldingId,
                       PersonId, PayLineId, BonusId
  money.rs             Money (i64 cents): parse, format, format_signed/whole/compact/plain
  money_fmt.rs         MoneyFmt<'_> (currency symbol + privacy-mode flag) and MASK (`••••••`)
  date.rs              Date (calendar date): today, month arithmetic, iso/short formats
  accounts.rs          accounts, snapshots, totals                               (net worth)
  accounts_history.rs  snapshot comparison, account status, history              (net worth)
  milestones.rs        named dates on net worth's history: what one may be, its place among the
                       snapshots, the figure recorded nearest it               (net worth)
  freshness.rs         balance freshness derived from snapshot dates and Balance::by (net worth)
  tiers.rs             Net worth Overview arithmetic: Tier, AssetClass, ClassSplit, Breakdown
                       canonicalization and wire validation, share parsing (`tiers_report.rs`:
                       liquid/investable/total totals, exact i128 split rounding, asset-class
                       rollups; `tiers_copy.rs`: debt-rule and membership copy;
                       `tiers_tests.rs`)                                           (net worth)
  balances.rs          the "Update balances" form's data: what it lists, saving it (net worth)
  attachments.rs       receipts on bills: what the book keeps of each file, what a file is (by its bytes),
                       its name, the Receipts tab's three lists                          (expenses)
  receipt_export.rs    the exported files' names and the CSV list beside them            (expenses)
  expenses.rs          categories, bills, periods, year/month/category rollups      (expenses)
  projection.rs        scenarios, assumptions, the projection engine             (projections)
  projection_edit.rs   adding, renaming, copying and deleting scenarios          (projections)
  life_events.rs       dated deposits and withdrawals on top of a scenario: when each counts,
                       what an account can't do (the rules in its header)           (projections)
  projection_saved.rs  saved forecasts: what is kept, its path through the engine, a day between two
                       months, names                                               (projections)
  projection_compare.rs  a saved forecast beside a snapshot: rows, groups, accounts on one side
                       only, what the groups say                                   (projections)
  projection_rates.rs  parsing and formatting annual rates in basis points       (projections)
  overview.rs          the Overview's figures, composition, biggest changes          (overview)
  book.rs              book colour (BookColor) and icon (BookIcon), each one of six and read
                       leniently; name rules, a name from a file's name, numbering a taken
                       name on; BookSummary                                          (books)
  trend.rs             an account's balances over the last 12 months             (net worth)
  holdings.rs          what an account holds: Quantity (8 decimals), Holding (a ticker, a coin,
                       metal by weight, or a name and amount), Allocation                (net worth)
  coins.rs             the bundled coin list: symbol, name, CoinGecko id
  credit.rs            credit card limits and utilization, one card's and the total   (net worth)
  currency.rs          the thirty currencies a book can be in (code and symbol), `Data::currency`,
                       `Data::set_currency`                                               (settings)
  invest.rs            what a regular investment grows to (the arithmetic is in its header)  (projections)
  pay.rs               salaries, the user's own tax and deduction lines, bonuses, raises;
                       take-home arithmetic (written out in its header)                      (pay)
  pay_tax.rs           Pay's income tax from the tax tables: a person's filing status and
                       state, the federal and state lines worked out (IncomeTax, Worked,
                       StateLine), a couple's share of one joint return (`income_tax_joint`,
                       JointShare), which year's table stood in (stand_ins); the rule and a
                       worked example in its header                                          (pay)
  pay_joint.rs         a household's pay: who files one joint return with whom, `Data::
                       pay_breakdown`, `pay_outlook`, `payday_take_home`, `household` (what
                       every screen uses); the rule and a worked example in its header       (pay)
  payday.rs            the payslip's Each payday column: shares that add up to the take-home
                       (largest remainder; the rule and an example in its header)            (pay)
  retire.rs            the Retirement test: year by year, grossed-up withdrawals, the gains
                       pool's cost basis, the earliest age, the 4% rule (the arithmetic and
                       worked examples in its header)                                  (retirement)
  retire_book.rs       Retirement's view of the book: what counts, how it's taxed, the known
                       cost of money taxed on gains (`known_cost`), the pots      (retirement)
  retention.rs         how long backups are kept: daily for 30 days, monthly for a year, a
                       deleted book's 60 days (the arithmetic in its header)          (backups)
  tags.rs              tags on bills: tidying a typed tag, searching the book's tags for what
                       is typed (TagSearch), the filter, rename/merge/delete            (expenses)
  periods.rs           Expenses' periods (B10): the choices, the matched comparison, month
                       buckets, the average's months (the rules in its header)          (expenses)
  spending.rs          Expenses' figures over any period: `BillSelection`, the window,
                       figures, months, categories, grid and list; `bill_months` for the
                       Month picker                                                       (expenses)
  spending_bundle.rs   single-pass rollup (`SpendingBundle`) of all Spending figures,
                       chart buckets, YoY categories and filter metadata                 (expenses)
  spending_change.rs   What changed? derivation (issue #24): matched category/payee/bill
                       diffs, Amount/Percent ranking, refund & undefined-percent rules   (expenses)
  spending_trend.rs    Trends derivation (issue #37, with `spending_trend_calc.rs`):
                       category/payee catalog, monthly buckets, rolling average over
                       complete months, incomplete/gap/before-records marks, typical
                       bill stats, per-month bills and payee/category breakdown          (expenses)
  flow.rs              Spending Flow arithmetic: signed category sums, net refunds,
                       largest-remainder shares summing to 100.0%, overflow folding and
                       single-scale ribbon packing (`flow_tests.rs`)                     (expenses)
  payees.rs            spending by payee (B9): the key, the ranking                     (expenses)
  budgets.rs           budget targets per category and year (carried forward), a month's and
                       the year's lines                                                   (expenses)
  reminders.rs         recurring bills (B3): occurrences, pending, matches, resolutions (expenses)
  subscriptions.rs     subscriptions (issue #36): what is saved, pause/archive/restore steps, and the
                       one rule for a reminder paused with its subscription (`reminder_state`,
                       `reminder_next`, `reminder_skips`)
  subscription_charges.rs  which of a payee's bills are one charge, and what to suggest
  subscription_report.rs   the Subscriptions page: charges, prices, next dates, totals, suggestions
  loans.rs             which debts a bill may pay, loan gaps, unlinked loans          (cash flow)
  income.rs            receipts (with optional `scheduled_origin`), Flow (income, spent,
                       linked), the savings rate, duplicate checks and source suggestions (cash flow)
  schedules_cadence.rs recurring income frequencies (Daily..Yearly, TwiceAMonth, Last day),
                       O(1) calendar slot arithmetic and Pay frequency mapping        (cash flow)
  schedules.rs         `IncomeSchedule`, single-payment exceptions, pending matches,
                       upcoming occurrences and status queries                        (cash flow)
  schedules_edit.rs    schedule edits (phase preservation, orphan detection), CRUD and
                       single-payment exception / skip / undo / moved-out queries     (cash flow)
  schedules_due.rs     deterministic idempotent due-payment recorder, collision holding
                       and pending-match resolution (with `schedules_due_tests.rs`)   (cash flow)
  schedules_pay.rs     remembered Pay origin (`PayLink`) and comparison against Pay
                       (`PayLinkStatus`, with `schedules_pay_tests.rs`)               (cash flow)
  release.rs           a release of Money: its version and sequence, its notes read as untrusted
                       text, the offer                                                    (updates)
  updates.rs           the phases of an update (`Phase`) and the one function that moves between
                       them (`step`)                                                      (updates)
  forecast.rs          Next 12 months forecast, trailing 12-full-month spending average
                       and Expected scenario comparison (with `forecast_tests.rs`)    (cash flow)
  cashflow_calendar.rs Cash flow Calendar derivation (issue #23): monthly grid, scheduled
                       income + bill reminder entries, separate unrecorded/recorded totals,
                       reusing schedule and reminder rules (`cashflow_calendar_tests.rs`) (cash flow)
  csv.rs               the CSV file contract: cells, quoting, the formula guard, amounts   (csv)
  csv_import/          reading, parsing and reviewing bank CSVs (pure model): reader.rs (UTF-8,
                       BOM, multi-line line numbers, 50,000-row limit), layout.rs (Chase credit,
                       Chase checking, Amex recognition; stable heading signatures; saved
                       column mappings; date-order inference and suggestions), parse.rs (one
                       internal sign, strict amount/date checks, row-error collection,
                       Match-columns preview), classify.rs (statement-only row kind),
                       payee.rs (conservative tidying), filename.rs (last-four and kind
                       hints), types.rs (source accounts, merchant rules, handled rows, row
                       identity, source-account suggestion), state.rs (row state enum, labels,
                       reasons, user decisions, debt links), categories.rs (rule / past-payee /
                       bank category and Pays-debt suggestions), transfers.rs (cross-account
                       transfer pairing), index.rs (on-demand HandledIndex, file coverage
                       exclusions, overlap collapse and row syncing), matching.rs (indexed
                       bill duplicate and deposit/schedule matching with payee similarity
                       ranking), recompute.rs (decision validation and state resolution),
                       review.rs (`ImportReview`, file management and recompute), preview.rs
                       (filters, counts, merchant groups, posting preview), actions.rs &
                       actions_edit.rs (`ReviewAction` step function), book.rs (`ImportData`
                       in `Data`, source accounts, mappings, rules, draft helpers), post.rs
                       (pre-post recheck and atomic all-or-nothing posting), fixtures/
                       (fictional Chase/Amex CSVs), *_tests.rs                                (csv)
  household.rs         the designed household (Home on Nov 20, 2026: 505 bills with 72 loan
                       bills linked, 7 reminders, 34 receipts, 2026 budgets) and its variants
  tax_tables/          bundled income tax tables, used by Pay (pay_tax.rs): mod.rs (the API and the
                       bracket arithmetic, written out in its header), data.rs (reads the two
                       files), federal.json and states.json (written by scripts/tax-tables.py),
                       tests.rs, spot_tests.rs (figures read in the IRS's and the states' documents)
  prices.rs            what fetched prices do: the day's snapshot, typed balances standing,
                       carried forward, undo; Balance provenance (By), Quote; the Prices
                       switch (`Data::prices_on`)                                       (net worth)
  places.rs            where accounts are held: groups, subtotals, the places that moved  (net worth)
  saved.rs             saved versus grew (B4): amounts between snapshots (`PaidIn`), the bills
                       that pay a debt, the split of a change into paid in and grew  (net worth)
  saved_change.rs      change breakdown between two snapshots (issue #28): waterfall parts,
                       contributors, linked debt bills and missing-input reconciliation (net worth)
  portfolio.rs         holdings across accounts (B8): by holding or by kind, weights, the
                       balances to review                                             (net worth)
  inflation.rs         today's money (B5): the rate, a projection converted, the calculator's
                       real figures (the arithmetic in its header)                  (projections)
  goals.rs             goals (B6): fixed targets on asset accounts, B(t), first reaches, the
                       target month, the list's order, Overview's nearest       (projections)
  month.rs             Overview's month section (B3, B2, B6): the four signals and their order (overview)
  monthly_review.rs    Overview's monthly review: a month's figures, its rows and what each can claim, the two
                       snapshots that stand for it, the saved note and finish                       (overview)
  grouping.rs          thousands grouping drawn as a number is typed: which digits a comma
                       follows (`comma_after`), the drawn text (`drawn`); none once the text
                       holds a comma; a pasted grouping's commas taken out
                       (`without_commas`) (the rules in its header)                      (ui)
  demo.rs              demo::data() (realistic, today() = 2026-11-20) and demo::extreme()
  demo_more.rs         the demo with later features' data: placed() (accounts held at places),
                       overpaid() (placed, with the credit card $120 in credit), tagged() (bills
                       with tags), held() (placed, with holdings in two accounts),
                       hoard() (held, with crypto accounts and physical gold and silver),
                       paid() (a couple's pay, income tax worked out from the tables),
                       paid_typed() (the same couple with every tax typed), retiring() (the
                       Retirement page filled in)
src/ui/                shared widgets (see docs/ui.md), theme, icons, buttons, the gallery;
                       grouping.rs: the replacements that draw a numeric field grouped
                       (`commas`, for `TextInput::replace_ranges`), and `draw` with its
                       `Prior` (the one call wherever a numeric field's text is set)
                       layout.rs: the page's available measure and the large-window tiers
                       (`Layout`: wide from a window of 1850, expansive 1760, at most 1378 or 2200), and columns
                       measured to their figures (`tracks`, `widest_figure`, `words_under`)
src/overview/          the landing dashboard (net_worth, tiles, month = this month's section,
                       lists, welcome = a new empty book); the monthly review: review.rs (the page, and the
                       way back other screens show), review_rows.rs (the rows' words), review_actions.rs (state,
                       what each button opens, leaving and coming back), scenes_review.rs, review_tests.rs
src/networth/          summary block + chart (summary.rs), Overview tab (overview.rs,
                       overview_breakdown.rs: figures, two rings + shared table, compact mode),
                       Overview subpages (overview_pages.rs: tier calculation;
                       overview_class.rs: class detail & split reconciliation;
                       overview_review.rs: Review accounts),
                       Net worth choices editor (choices.rs, choices_view.rs: direct and Add/Edit child modal),
                       accounts/compare table (table.rs),
                       balance dates (freshness.rs, freshness_copy.rs, scenes_freshness.rs,
                       freshness_tests.rs, freshness_more_tests.rs),
                       place headings + the "Held at" field (places.rs), the credit card band,
                       a card's figures and the "Credit limit" field (credit.rs), snapshots (history.rs),
                       milestones (milestones.rs: the list, the form and what the chart marks;
                       scenes_milestones.rs, milestones_tests.rs),
                       an account's own page (account.rs) and what it holds (holdings.rs,
                       holding_form.rs, holding_cost.rs: the cost basis and Cost and gain),
                       Saved vs grew (saved.rs: By account tab; saved_form.rs: Money in and out, a
                       debt's payments, Choose an interval; change.rs, change_chart.rs,
                       change_rows.rs, change_detail.rs: Breakdown waterfall and What changed;
                       scenes_change.rs, change_tests.rs), Holdings (portfolio.rs: the tab, a
                       holding's page, Review balances, Where is the holding?), dialogs,
                       actions.rs, scenes_overview.rs, scenes_saved.rs, scenes_holdings.rs,
                       scenes_credit.rs, credit_tests.rs,
                       tests.rs, overview_tests.rs, overview_more_tests.rs, update_tests.rs,
                       places_tests.rs, holdings_tests.rs, saved_tests.rs
src/expenses/          five views under a fixed row (mod.rs: View, the switch, the scope):
                       Spending (spending.rs): the period (period.rs: the picker with Month submenu, Choose
                       dates, the date line and "Which dates are compared?"), stat strip +
                       monthly bars (summary.rs), by category + grid (tables.rs), Flow view
                       (flow/mod.rs: diagram layout and interactions; flow/canvas.rs: Bezier
                       ribbons, hit-testing and category swatches; flow/detail.rs: net refunds,
                       no-streams state and overflow list), bills tab (bills.rs, with Export
                       CSV, the payee and budget drills), Payees (payees.rs); Budgets
                       (budgets.rs, budget_grid.rs, budget_editor.rs); Recurring bills
                       (recurring.rs: the well, the reminders, suggestions; reminder_form.rs:
                       the reminder form, the match review, delete) with its Subscriptions page
                       (subscriptions.rs: the switch, headline, table, suggestions, empty states;
                       subscription_detail.rs: the price history card; subscription_dialogs.rs:
                       Review, bills, Pause, Archive; subscription_actions.rs: state and handlers;
                       scenes_subscriptions.rs; subscription_tests.rs); What changed? (change.rs:
                       headline, period/tag filters, no-prior/empty states; change_actions.rs:
                       selection pinning, stacked-layout reveal and stale-state pruning;
                       change_chart.rs: diverging bar chart and Amount/Percent toggle;
                       change_detail.rs: category detail card and virtualized payees;
                       change_bills.rs: side-disambiguated virtualized bill list;
                       scenes_change.rs; change_tests.rs, change_edge_tests.rs); Trends
                       (trends.rs: headline strip, subject picker, empty states;
                       trend_actions.rs: selection pinning, return preservation,
                       stale-state pruning; trend_chart.rs: MonthBars rolling average,
                       incomplete/gap marks, readout, caption; trend_detail.rs: selected
                       month's virtualized bills; trend_breakdown.rs: virtualized
                       payee/category table; scenes_trends.rs; trend_tests.rs,
                       trend_edge_tests.rs); the bill dialog
                       (with "Pays debt"), categories
                       dialog, tags (tag_input.rs, tags.rs), actions.rs, scenes_flow.rs,
                       tests.rs, flow_tests.rs, flow_nav_tests.rs, flow_scroll_tests.rs,
                       tags_tests.rs, budget_tests.rs, recurring_tests.rs
src/cashflow/          Cash flow (B2 + recurring income schedules, Calendar & Next 12 months):
                       mod.rs (5-tab fixed view row, Ui, period picker), months.rs (By month:
                       figures, months table, month detail, Choose dates), income.rs (Income
                       list with `From schedule` marks and `Just recorded` review batch),
                       receipt_form.rs (Add / Edit income, Pay buttons, scheduled
                       duplicate/delete confirms), source_input.rs (Source suggestions),
                       loans.rs (loan gaps, Link a bill, months review), due.rs (due-payment
                       triggers and quiet inline review strip), schedules_view.rs +
                       upcoming_list.rs + upcoming_rows.rs (Schedules upper table, virtualized
                       Upcoming payments, Undo bar, month drill), schedule_form.rs +
                       schedule_form_view.rs + schedule_form_extras.rs + schedule_confirms.rs
                       (New/Edit schedule, live preview, typed-first / orphan / delete /
                       pending confirms), payment_dialog.rs (Change one payment, Choose month),
                       calendar.rs + calendar_grid.rs + calendar_list.rs + calendar_actions.rs
                       (Calendar view: month picker, summary totals, Sunday-first grid,
                       virtualized dated list, cached selector, in-place entry actions),
                       ahead.rs + ahead_table.rs (Next 12 months spending trial, stats,
                       12-month table & bars, Projections comparison), scenes.rs,
                       scenes_schedules.rs, scenes_calendar.rs, tests.rs, schedules_tests.rs,
                       calendar_tests.rs, ahead_tests.rs
src/receipts/          receipts on bills (issue #59): files.rs (the bill form's files, waiting for Save), form.rs
                       (the form's section, drops and pastes), actions.rs (attaching, looking for
                       files, the store's answers), draw.rs (decoding off the UI thread, the preview
                       cache, the seam for PDF and HEIC), heic.rs (ImageIO; the other module with `unsafe`),
                       picture.rs (a preview or what stands in for it), viewer.rs and viewer_actions.rs,
                       export.rs, scenes.rs; the tab is expenses/receipts_tab.rs, the model
                       model/attachments.rs and model/receipt_export.rs
src/csv.rs             CSV export (B7, bills and snapshots): state, the filters carried in, the
                       write on the store's thread (never into Books or the history);
                       csv_dialog.rs (the dialog and its preview), csv_scenes.rs
src/import/            CSV import screens and app operations: mod.rs (`Ui`, `ImportView`,
                       `ImportError`, draft strip, post banner, single selection/reset paths),
                       actions.rs (`impl App`: source accounts, rules, start/update/step/
                       resume/leave/discard/confirm/post draft through `App::edit`),
                       read_job.rs (off-thread `Job::ReadCsvFiles` with 20 MiB cap),
                       files.rs & picker_accounts.rs (`PickerState`, `StagedFile`,
                       `StagedAccount`, `StagedAccountId`, `AccountStatus`), picker.rs,
                       picker_preview.rs, picker_actions.rs (Choose CSV files + Change
                       columns), mapping.rs & mapping_view.rs (Match columns), review.rs,
                       review_actions.rs, transactions.rs, merchants.rs, detail.rs,
                       detail_actions.rs, tags.rs, copy.rs (labels, explanations, notices),
                       dialogs.rs, post_dialog.rs, scene_data.rs, scenes.rs, tests.rs,
                       store_tests.rs, ui_tests.rs, picker_tests.rs, account_tests.rs,
                       staged_account_tests.rs, review_tests.rs, review_r2_tests.rs,
                       fixes_tests.rs
src/projections/       chart + horizon (chart.rs), assumptions, milestones, dialogs, tests.rs;
                       life.rs: the second view, Life events (life_list.rs: the list and its words;
                       life_form.rs: Add/Edit event, Delete; life_tests.rs, life_form_tests.rs);
                       invest.rs: the third view, "A regular investment" (invest_table.rs: its
                       years table; invest_tests.rs);
                       inflation.rs: Today's money and its rate popover; the fourth view, Goals
                       (goals.rs: the question and the list; goal_form.rs: Add/Edit goal, Delete;
                       goal_page.rs: a goal's own page; goals_tests.rs); month_field.rs: a month in
                       either form; the fifth view, Saved forecasts (saved.rs: the figures, the chart,
                       the picker; saved_table.rs: what made the difference; saved_page.rs: Saved
                       assumptions; saved_form.rs: Save, Rename, Remove; saved_tests.rs); scenes.rs, scenes_inflation.rs, scenes_goals.rs, scenes_life.rs,
                       scenes_saved.rs
src/updates/           updating Money (docs/spec/updates.md): mod.rs (Ui, the working threads, the checks
                       before a restart, `poll_updates`), source.rs (the Source seam: GitHub, or a
                       test's stand-in), github.rs (the feed, the signatures, the offer a download is
                       bound to; macOS and tests), mac.rs (the bundle, the swap's helper,
                       `at_launch`; macOS only), button.rs (the footer's button and its card),
                       dialogs.rs (the dialog, the notes, the strip, the cover), words.rs (all the
                       wording), scenes.rs, tests.rs (the flow, clicked), github_tests.rs (real
                       signatures with a test key)
src/prices/            Refresh prices: mod.rs (the button, shown while the book's Prices switch
                       is on; the currency question, banner, undo, the fetching thread),
                       source.rs (the Source seam: Online = Yahoo for tickers and metals,
                       CoinGecko for coins, over ureq/rustls; Canned for tests), fixtures/ (real
                       answers from both services, trimmed, read by the tests)
src/pay/               Pay: mod.rs (Ui, scenes, the page, household strip), person.rs (summary,
                       the payslip table, what if), future.rs (bonuses, coming years, past
                       salaries), forms.rs (person, salary, raises), line_forms.rs (line, bonus),
                       tax.rs (income tax from the tables: the form's filing status and state,
                       the notes under the payslip, the page's closing statement), tests.rs,
                       tax_tests.rs
src/retirement/        Retirement: mod.rs (Ui, scenes, the page, the answer card), inputs.rs (the
                       dials), lists.rs (what counts and how it's taxed, other income and its
                       dialog, the year table, the assumptions)
src/settings/          this book (name, colour, icon, currency, password and Touch ID, the Prices
                       switch, file, export: security.rs has the password and prices lines), all
                       books, and this Mac (mac.rs: appearance, text size, how long books stay
                       unlocked, the log file)
src/backups/           Backups: mod.rs (Ui), state.rs (what the store says: every book's copies, the
                       extra folder), history.rs (the history on this Mac and its catalog, on the
                       store's thread), receipts.rs (receipts in it, each once), in_extra.rs (receipts on their way to the
                       extra folder), readable.rs
                       (readable copies and receipts after a password), extra.rs (the extra folder), page.rs (the page),
                       settings_lines.rs (the two lines in Settings), dialogs.rs (choosing and stopping the folder, readable
                       copies after a password, the first-launch recovery list), restore.rs (the
                       import preview in a backup's words), actions.rs, scenes.rs, tests.rs
packaging/             Dockerfile, build-mac.sh, package-mac.sh, icon/make_icon.py + Money.png (the artwork)
scripts/snaps.sh       render scenes in light and dark
scripts/release        build, sign and check a release; publish it with --publish (docs/build.md)
scripts/tax-tables.py  download, check and write the bundled tax tables (standard library only)
```

### `App`

```rust
pub struct App {
    pub data: Data,            // the open book's document; read freely, change only via App::edit
    pub book: Option<String>,  // the open book's name; None: no book (the first-launch screen)
    pub today: Date,           // use this, never Date::today(); the real app keeps it with the calendar
                               // (App::roll_date, from poll); fixed in scenes and tests (demo::today())
    pub route: Route,          // Overview | NetWorth | Expenses | CashFlow | Projections | Pay | Retirement | Settings | Widgets
    pub notice: Option<String>,// shown above every screen (load problem, save failure)
    pub sidebar: PaneState,
    pub placement: Option<WindowPlacement>, // the window's last place (on_placement), saved on quit
    pub remember_view: bool,   // only the real app saves view_prefs; scenes and tests never do
    pub appearance: Appearance,// Auto | Light | Dark: this Mac's (ui::theme), set in Settings
    pub text_size: TextSize,   // five steps of UI zoom: this Mac's
    pub log: Log,              // crate::log: off in scenes, in memory in tests, the file in the app
    pub books: books::Ui,           // the folder's list, switcher, book dialogs, busy, note,
                                    // locked (the lock screen), security (the open book's lock)…
    pub overview: overview::Ui,     // one per feature, defined in the feature's module,
    pub networth: networth::Ui,     // the feature's to extend (open dialogs, drafts,
    pub expenses: expenses::Ui,     // selections, chart hover, chosen year/horizon…)
    pub cashflow: cashflow::Ui,     // Cash flow's period, view, receipt form, dialogs
    pub csv: csv::Ui,               // the CSV export dialog and its result
    pub import: import::Ui,         // CSV import transient state (review page, picker, mapping, dialogs)
    pub projections: projections::Ui,
    pub pay: pay::Ui,
    pub retirement: retirement::Ui,
    pub settings: settings::Ui,
    pub gallery: ui::gallery::Ui,
    /* pub(crate) store; private: waker, dirty flag, last save error */
}
App::new(data, Option<Store>, today)   // the book "Home" (SCENE_BOOK); with a store, <root>/Books/Home.json
App::scene(data, route)                // no store; books.list is the one scene book
App::start(startup, root, trash, today)// what main runs: books::migrate::startup's result
app.edit(|d| …)  app.symbol()  app.navigate(route)  app.is_dirty()  app.saves()
app.book_name()  app.book_color()  app.book_path()  app.books_busy()
app.switch_book(name)  app.open_new_book()  app.open_import(tx)  app.open_rename_book(name)
app.open_delete_book(name)  app.export_copy(tx)  app.refresh_books()
app.set_appearance(a, tx)  app.set_text_size(size, tx)  app.copy_log(tx)  app.set_prices_on(bool)
app.set_touch_id(bool)  app.leave_book()  app.show_first_launch()  app.remember_view_now()
app.page_switched()        // main's poll: the screen, page or view changed (that frame lands at once)
```

- **Mutations.** Every change to saved data is `self.edit(|d| …)`. It marks the document dirty;
  `poll` (start of each frame and right after handlers) hands a clone, **with the open book's
  path**, to the `Store`'s thread, which coalesces bursts (writes 400 ms after the last edit, at
  most 2 s after the first) and writes atomically. Both normal quit and window close call
  `App::may_quit` before teardown (`exit.rs`), and a restart into an update the same checks
  through `App::may_restart`. The store must confirm success within five
  seconds, including any work generated by replies. On failure the book stays open with
  Retry, Save a copy and Cancel quit. A separate thread creates and verifies the new file
  under the open book’s key. Recovery never replaces an existing file. The warning strip
  offers the same save-and-quit choice so that a single copy suffices. Managed locations
  are resolved at startup, leaving only the destination drive to check. Views never write.
- **Book operations go to the same thread, in order** (`store::Job`: List, Open, Unlock,
  UnlockWithTouchId, Lock, Expire, TouchId, SetPassword, Create, Inspect, Import, Rename,
  Trash, Export). Every job and what it came to is written in the log (`store_words.rs`). A pending save is always written before a job runs,
  so "save Home, then open Nora" can't happen the other way round. `poll` takes the
  `store::Reply`s and `App::handle_reply` (`books/replies.rs`) acts on them. While a job that
  changes the open book is under way (`books.busy`), its dialog stays open with its button off
  and menu commands wait, so nothing can be typed into a book being renamed or deleted. A save
  sent for a book renamed meanwhile follows it to its new name; one for a book in the Trash is
  refused and reported, never written. Opening a book clears any such redirect at its name (a
  file put there in Finder is its own book). **While the open book's last save has failed, no
  other book is opened, created or imported in its place** (`Worker::refusal`): its newest
  edits exist only in memory, so the app stays in it, says why, and hands the data over again
  on the next try (`App::resave_after_failure`, also on quit). The same holds for moving
  that book to the Trash (the file would be behind the screen) and for locking it (the edits
  would go with the document: `Reply::LockRefused`, and the lock timer asks again a minute
  on or once another save has been written, until the book is given a new window), and a
  rename takes the record of the failure to the new name. A save that reaches the store
  after its book was locked (a book this session knows as encrypted and holds no key for) is
  refused and reported but not recorded as holding the app (the app no longer has that
  book); a plain book whose file was replaced by an encrypted one is still on screen, so its
  refused save is recorded like any other. `App::checked_save` polls once more after waiting, so a switch or
  rename still under way at quit is acted on before the view is remembered. Names a new or
  renamed book can't take come from `App::taken_names`: the listed books and the open one,
  even if its file has been moved in Finder. During a switch, a lock or a password
  rewrite, the app stops edits and holds price replies until the worker answers.
- **Feature methods** live in the feature's own `actions.rs` as `impl App { … }` blocks (Rust allows
  impl blocks anywhere in the crate), so nobody edits `app.rs` to add one. Pure data operations go
  on `Data` in the feature's model file, with unit tests, and the `App` method wraps them in `edit`.
- Feature `Ui` structs must be `Default` (`App::new` builds them with `Default::default()`).
  `App::open_book` resets them all when another book opens (keeping the screen, the sidebar
  and the projection horizon).
- **Menu bar and shortcuts** (`menu.rs`). macOS gives the app menu (About, Services, Hide,
  Quit ⌘Q → `on_quit_request` → `App::may_quit`); `rune_app` adds `App::standard_menus` (Edit: Undo, Redo,
  Cut, Copy, Paste, Select All for text fields; Window: Minimize ⌘M, Close ⌘W) and the items in
  `menu::COMMANDS`: About Money; Check for Updates… (the one command that also works with no book
  and over an open form); Settings… ⌘,; File › Add Bill… ⌘N, Add Income… ⌘I, Add
  Account… ⇧⌘N, Update Balances… ⌘U (each switches to its screen and opens its dialog, from
  anywhere), New Book…, Import a Money File…, Export CSV…, Manage Books… (no shortcuts,
  `menu::NO_KEY`; the switcher's commands), Lock Now ⇧⌘L (nothing in a book without a
  password); View › Overview ⌘1, Net Worth ⌘2, Expenses ⌘3,
  Cash Flow ⌘4, Projections ⌘5, Pay ⌘6, Retirement ⌘7, Go To… ⌘K (`crate::goto`; ⌘K
  again closes it, the one command its own dialog doesn't hold back), Toggle Sidebar ⌃⌘S
  (⇧⌘B also works). Commands do nothing while a dialog is open, a book job is under way, or there is
  no book. To add one, add a row to `COMMANDS`; the menu item and the key handler both come from
  it, and `menu_tests` checks shortcuts are unique and parse. Buttons elsewhere that do the same
  thing call the same function (`menu::update_balances`, `menu::add_account`, `menu::add_bill`).
- **Closing the window quits** (one window, `on_close_request` checks the save first). Decided in the polish pass:
  simpler than a windowless app that keeps running, and nothing is lost either way.
- **View choices between launches** (`view_prefs.rs`): window place and size, the screen, the
  sidebar, **the open book**, **the migration note until it's dismissed**, Projections' horizon
  and edited scenario, and **this Mac's settings**: how long books stay unlocked, which books
  the Touch ID offer has been made for, the appearance, the text size and privacy mode
  (`hide_amounts`) — these five, and
  which books were shown locked, are also written the moment they change, off the UI thread:
  `App::remember_view_now`; such
  writes land in the order they were asked for, the newest winning, and asking for one never
  waits on a file: `view_prefs::Turns`). They live in Rune's preferences store (`rune::prefs`,
  `~/Library/Application Support/local.money.app/prefs.json`), not in a book file: they aren't
  the user's data. Read once in `main`, written in `on_quit` (and once in `main` right after
  a migration, so the note survives a crash); ignored when missing or nonsensical.

### A screen

```rust
// src/<feature>/mod.rs
#[derive(Default)]
pub struct Ui { /* transient state */ }
pub const SCENES: &[Scene] = &[("<feature>", |s| *s = App::scene(demo::data(), Route::X)), …];
pub fn view(s: &App, cx: &mut Cx<App>, k: &Kit, layer: &mut Vec<El>) -> Screen
```

- `k` is this frame's kit (light or dark, built by `ui::theme::kit`). Read colours from `k.c`, type
  from `k.ty` and `ui::theme`, never raw colours.
- `layer` collects overlays: pass it to `FormDialog::build`, `ConfirmDialog::build`, `Select::build`,
  `DateInput::build`, menus, popovers. The shell mounts it above the window (`rune_kit::root`).
- Return `TopBar::new("Title").subtitle(..).scope(control).action(button).over(page(k, layout,
  "<feature>", sections))`. The `TopBar` goes in the window's toolbar (the shell adds the
  sidebar toggle, the switcher when the sidebar is hidden, and "● Book ·" before the subtitle);
  scope controls (a year, a filter, a horizon) follow the title, actions sit at the end, the
  main one last. `page` scrolls, pads, caps the width and keeps scroll position per screen.
- Keys are feature-prefixed: `networth/add-account`, `networth/account-{id}`, `expenses/bill-{id}`.
  Use record ids, never list indices. Shared widgets don't key their root, so **key what you put
  in a list** (`StatCard…build(k).key("overview/net-worth")`); duplicate sibling keys panic in tests.
