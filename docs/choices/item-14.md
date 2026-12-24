# Item 14: cash flow, budgets, goals and their reviews

**Decided while building item 14's phase 2** (the engineer's choices within the designs):

- The Spending period, Budgets' place, Cash flow's period, the payee and budget drills and
  the CSV dialog are this session's, per open book (`App::open_book` resets them); nothing
  of them is saved. A calendar year in Expenses keeps the year arithmetic exactly; Overview
  keeps the calendar year whatever Expenses shows.
- The designed household (`model::household`) is `demo_more::paid()` with Home's house icon,
  the three loan bills a month from December 2024 (linked, answering three monthly
  reminders), Water, Fiberlink, City Power & Light and Waste Services reminders, 34 receipts
  and the 2026 budgets; `demo::data()` is unchanged.
- A budget's bills open on Spending under a temporary period and a category chip; the
  Budgets segment (or Back to budgets) puts Spending's own filter back.
- A bill saved from a reminder answers that occurrence only when it is positive and pays
  the reminder's debt (or the reminder has none); a refund, or a bill moved to another debt,
  says the reminder is still open. Deleting a bill that answered one, editing it into a
  refund or off the reminder's debt opens the occurrence again, said in the status line.
- Cash flow's month detail opens Spending's bills on that month's dates (with a "Linked
  loan bills" chip for that link); the receipts link opens Income on those dates.
- CSV: written by the store's thread through a temp file beside the destination (as an
  export is), refused inside Books or the backup history; the log names the destination
  and the row count, never a cell. File › Export CSV… and Settings start on every bill
  (on Net worth, File starts on every balance).

**Decided while building item 14's phase 3** (the engineer's choices within the designs):

- **Format level 3** adds four things to a book, all left out of the file when unused:
  `paid_in` (amounts between adjacent snapshots, per account, with a debt's optional
  adjustment), `holding.cost` (an optional total cost basis), `goals` and `inflation`
  (`custom_bp`, the book's own rate). A level-2 build opens such a book read-only.
- Switches the designs draw label-sized (Expenses' and Cash flow's view rows, the scope
  switches, Net worth's tabs, Projections' views) are measured to their labels
  (`theme::segments_width`), not the kit's equal segments.
- Saved vs grew: a debt's linked bills, when it has any in a pair, are what was paid in
  (their sum plus the adjustment). An edit that would bring the first linked bill into a
  pair holding an entered amount (saved, or typed in an open Money in and out), or take the
  last one out of a pair holding an adjustment, is first run on a copy
  (`model::saved_links::link_changes`): it asks "Use the linked bills instead?" (440 pt,
  Cancel the default, one line per pair oldest first, "Use bills") or, with only orphans,
  "Remove this adjustment?" ("Continue"), and the agreed edit clears the amount or the
  adjustment in the same edit (`networth::link_question`; saving or deleting a bill, Link
  bill, Update balances). Deleting a bill says it in its own confirmation ("This also
  removes the … adjustment for … from … through …."). Cancel aborts the edit and leaves its
  dialog open. A debt row with no bill in Money in and out offers Link a bill for the
  pair's own dates. Snapshot dates are the opening of their day: a bill on the later
  snapshot's date belongs to the next pair.
- Holdings across accounts: groups are by ticker (case-insensitive), coin id, metal or the
  holding's name; the ring's centre is one decimal at thousands ($116.5K). Its rows open the
  holding's own page; Review balances lists accounts whose holdings differ from the balance.
- Today's money is remembered by book name in this Mac's view choices; a rename carries it
  to the new name and a deleted book's goes with it. The Inflation popover has no "expanded" accessibility state (Rune has none).
  The chart's axis keeps Money's fitted ticks rather than the design's 1.048 ceiling.
- Goals: the month picker is a popover with a twelve-month grid and a year stepper (not two
  Selects: a kit Select's list opened inside a popover inside a dialog would draw beneath the
  popover). At 860 the question keeps the horizon's segmented control (it fits) and the list
  joins balance and target ("$35,053 of $40,000"). A goal whose accounts lack a balance in
  the latest snapshot (or are gone) is listed last with "Update the accounts for this goal."
  A passed target month shows what was recorded that month ("Recorded in Mar 2027: …") or
  "No snapshot for …". The milestone chip on Scenarios is a button to Goals with its target.
- The Overview's cash row opens Cash flow's month detail for this month; the budget row opens
  Budgets on this month with that category's row scrolled to the middle (Budgets has no
  selected row to put Gas in).

**Decided in review round 1** (2026-12-13; three outside reviews, every change tested):

- **A book from a newer Money, both ways** (`ui::edits`): the `Off` scope covers the screens
  and the dialogs they share (the bill form, Link a bill, the link question); a control's
  own `.disabled(..)` never turns the lock back off (`row_edit(..).disabled(x ||
  locked())`); Skip once, Use existing, Review, Link a bill, Log bill, Add cost, the
  Inflation Apply and the reminder and goal forms' choices are off; Export CSV is off with
  B7's "CSV export isn’t available in a read-only book." (`csv::NEWER`). What only looks,
  filters, navigates or makes another book stays on: `edits::looking()` lifts the scope
  (Choose dates, the Goals what-if, View reminders, New book, Show all bills, the Backups
  page) and `FormDialog::only_looks()` keeps a Done dialog's button on (Review balances,
  Review months, a month's detail; its Add income still goes).
- **Menu commands wait for every dialog**: each feature's `Ui::dialog_open()`, ORed in
  `menu::dialog_open`; `app_tests::every_scene_renders_in_both_themes` checks it for every
  scene whose accessibility tree is a modal's (a few menus and popovers excepted).
- **Entering a screen starts at its start** (`App::navigate`): Expenses on Spending (a
  drill ended), Cash flow on By month, Holdings and Goals on their lists. What opens a page
  sets it after navigating.
- **A reminder edited** (`Reminder::reschedule`): a new repeat or next date starts the
  schedule at that date exactly; an answer on or after it stays as the new schedule's
  occurrence in its month when there is one, every other is kept with its date and bill
  (`earlier`), so no bill is ever offered as a match twice. Resuming one on an archived or
  removed debt asks for another or None.
- **Linking a payment** (`Data::reminder_linked_by`): answers a reminder only when it is that
  reminder's bill (an active reminder for the debt, the bill's payee and category, the
  month's unanswered occurrence, exactly one), and Link a bill says "This also clears the
  {date} reminder for {payee}." first. A choice the search hides is never what Link bill or
  Use this bill links. Both lists show every candidate (virtual rows). From Saved vs grew
  the list is its exact dates and any bill but zero (a refund corrects the payments). Use
  this bill goes through the link question like every other linking edit, and Use bills
  over a saved amount shown in Money in and out clears both. A debt's payments close when
  their last bill goes.
- **A snapshot moved to a free date keeps its id** (`Data::save_snapshot`), so Saved vs
  grew's entries stay while it keeps its neighbours; the count asked about first is the
  save's own.
- **Accounts and categories that go**: archiving a debt pauses its reminders (bills keep
  their links); deleting one with no history unlinks its bills and pauses and unlinks its
  reminders, which its confirmation says. A goal never counts an account that is gone or is
  now a debt; the goal form lists it so it can be unticked and won't save it. A category a
  bill, a reminder or a budget names is in use (archived, never deleted).
- **Drills** (`App::start_drill`, `end_drill`): a budget's bills and a Cash flow month's open
  on Spending with Utilities only, a tag filter and the category set aside and put back when
  the drill ends; a Cash flow month is a removable date chip over Spending's own period.
  Choosing a period ends a drill.
- **Cash flow's loans**: a gap needs its due date inside the chosen dates and counts a payment
  anywhere in that elapsed month up to today. A month neither paid nor a gap
  (`Data::loan_notes`: a skipped occurrence, a paused schedule, no schedule and nothing yet
  this month) qualifies the rate as Logged bills only, on Cash flow and the Overview, and
  its detail says why; a payment outside the chosen dates is said in the detail. The
  Overview's cash row (or a missing loan in its place) needs income this month; without it
  the loan's reminder shows on its own. A net refund keeps its minus in Spent.
- **Budgets' This year** runs to the current month (December for a past year), whatever month
  This month last showed.
- **The milestone chip is the Goals question**: its target (typed, the chip's, or a million)
  is what the chip and the chart's marked month answer; "$1 million" or the grouped amount;
  "reached" at the start; "Future amounts" in a book not in dollars.
- **A holding's page**: one row per account (keyed by account), metal in troy ounces so one
  price compares like with like, prices in `Holding::price_words` and compared to eight
  decimals.
- **CSV**: Choose dates (Export dates, its own preview, Use dates; each dataset keeps its
  last dates on the list); the preview's cells are the file's (with the apostrophe), and
  whether any is guarded is asked without building the file; the formula guard looks past
  any leading whitespace; the managed-folder check compares resolved paths; an answer is
  said only for the write this book's dialog started, and Cancel waits while one is under
  way.
- **Payees** fold case as Unicode does where lowercasing differs (Straße, STRASSE); a payee
  typed as "No payee" reads "No payee (named)" beside unnamed bills. A bill or income added
  outside the period shown keeps the period and says so, with Show bill / Show entry.
  Income sources' ids are kept apart from All sources.
- **Return on a focused row** does what a click does, everywhere a row is a button; radio
  rows in dialogs keep Return for the default button.
- **Cash flow's Income list** works out its sources once a frame and builds only the rows in
  view (600 receipts: 174 ms a frame before, 12 ms after; a keystroke in Add income 167 ms
  before, 1.9 ms after, `perf_cash_flow_income_with_ten_years_of_receipts`).
- The original folder-lock warning has been superseded by the read-only policy above.
- The readable-copies question always says "Money can’t remove copies you saved
  elsewhere." when no extra folder was ever chosen. A book set aside by an older Money whose
  name is taken says where the file is and how to open it. Restoring an encrypted copy stays
  a restore through its password; importing or restoring a newer file is refused at its
  preview with the newer-Money words.

**Decided in review round 2** (2026-12-13; the same three reviewers; every change tested; no
new saved field, `LEVEL` stays 4):

- **Quote round trips** now keep the JSON decimal number itself
  (`model/prices/decimal.rs`). A holding and a snapshot share the same valuation,
  rounded once at the cent. Its unit price comes from the quote.
- **Nothing under Backups is followed through a link** (`history::copies_in`, adoption, the
  temp sweep, expiry, pruning, readable-copy removal; `history::linked` for the extra
  folder's reads): a link is never read, written or removed through, and a book whose
  folder's place is taken by one gets a folder of its own. A deleted book's expiry removes
  only copies made by the day it was deleted, and a copy kept while the catalog can't be
  read prunes nothing (the folder may be a deleted book's). The catalog's name is reserved
  only at the history's top (a book called "Catalog" is copied like any other). A Backups
  folder that can't be written keeps its error's kind (the permissions wording). Export a
  copy and a newer book's raw export are refused inside the history (`folder::in_history`,
  `MANAGED_EXPORT`), as a CSV is.
- **The extra folder's generation** (`extra::Generation`, shared by the store's thread and the
  folder thread): every choice of folder and Stop copying starts a new one; every ask and
  answer carries it; a copy checks it before each write and an older answer changes nothing.
  Start copying and Try again say "Checking folder…" until the folder thread has answered
  (`Reply::FolderDone`; Try again ends with `Ask::Settle`); a folder that can't be made the
  extra folder once its review has closed is said in the notice. One copy the folder won't
  take stays waiting and the others still go; a folder that has gone stops the run.
- **Startup notices add up**: the next launch's note about a book saved without a backup goes
  after whatever the start said.
- **Loan months** (B2, Loan gaps): an occurrence answered by a bill dated after today is still
  checked for a payment in its month; one answered by another month's actual bill is no gap
  but qualifies its month (`Unsure::Elsewhere`, "No payment recorded in …"); "outside these
  dates" looks at that month's own payment; a month detail opened from a mid-month start
  finds its notes.
- **Saved vs grew**: an adjustment staged in Money in and out (or typed in a debt's payments)
  is asked about like a saved one before an edit leaves it with no bill, and goes with it;
  an entry stands only while its pair is adjacent and its account recorded at both ends
  (clearing a balance breaks it, asked about with the balances proposed); Undo after Refresh
  prices is withdrawn once an entry hangs on the snapshot or a balance it would remove.
- **A debt bills pay made into another kind** (an asset, a credit card) is treated as deleting
  it is (`Data::unpayable_links`): bills keep their spending without the link, reminders
  pause and lose it, its adjustments go; Edit account says so under Category before Save.
- **A holding's page**: one price only when every holding has it, to eight decimals, a coin's
  fetched price while it gives the value, never one quoted in another currency
  (`portfolio::prices_of`); an account holding the same thing at two prices reads "Varies".
- **Goals**: an archived account recorded at zero is a known balance, flat at zero.
- **Reminders**: Resume shows the original schedule's first date on or after today; saved
  unchanged, the anchor (and its day of the month) stays and the occurrences passed while
  paused are recorded as skipped (`Reminder::resume_at`). Rescheduling maps answers kept
  from earlier schedules too. Deleting a bill that answered one says "The {date} reminder for
  {payee} will be open again." first, and the "is open again" line also shows on Spending.
  Reopening an answer kept from an earlier schedule is not done (a question for the owner).
- **Drills** keep the destination's own selection: a Spending drill sets aside and puts back
  the bill search, the payee, the payee search and the lower tab too; a Cash flow month's
  income entries open under a removable date chip (`cashflow::IncomeDrill`) over Cash flow's
  own period and source, put back when the chip goes, By month is chosen or the screen is
  entered. Show bill clears a filter that would hide its bill.
- **Cash flow**: Income with no receipt in the dates is 22, as By month is; Review loans
  opens "Loans without linked bills", every such loan with its actions; a review stays
  behind the edits made from it until nothing is left in it; the Overview's Review {month}
  opens over the current year; the Income list's Date header sorts newest or oldest first;
  Add income's Source suggests the book's sources by prefix (six, most recent first; the
  arrows, Return, Escape; Tab keeps what was typed); Cash flow's empty Add bill is off in a
  newer book (`EmptyState::before_edit_action`) and the Overview's Review {month} on.
- **Smaller**: Delete account says "nothing else changes" only when nothing else is listed;
  the No payee drill is named in the CSV dialog; Budgets' grid cells are keyed
  `expenses/budget-grid-{category}-{month}`; the goal form's total adds only accounts that
  count; Use an existing bill works out the answering bills once a frame
  (`Data::resolving_bills`); rows in dialogs' scrolling lists draw their focus ring inside.

**Decided in review round 3** (2026-12-13; the same three reviewers; every change tested; no
new saved field, `LEVEL` stays 4):

- **An approval is for the exact change it was asked about**: Update balances' "Change these
  snapshots?" Continue carries the date and balances it was given for (`update::Proposal`);
  any other proposal asks again, and cancelling a later question (the link question) drops
  it.
- **The extra folder while another is being looked at** (`Worker::choosing`): nothing is sent
  to the folder chosen before; once the new one is recorded the generation moves on again
  (so nothing asked under the choice's own generation writes to the old one); a choice that
  fails sends what waits to the old folder again.
- **A parent dialog waits behind its child, unmounted** (`cashflow::loans::editing_from_review`:
  Link a bill, the bill form, the match question, the link question, Add income): a month's
  detail and the reviews come back on the same month when the child finishes or is
  cancelled; Add income from a month keeps the month. A review closes itself only when
  nothing is left in it (Use this bill settles it too; Review loans when no loan is left).
- **Cash flow's dates**: Income for dates that haven't come is By month's "These dates
  haven't arrived yet"; the picker's tooltip and Choose dates name such dates as chosen
  (`App::cashflow_named_span`), never a range ending before it starts. With no receipt in
  the dates the page's Add income is the only primary one. Review loans only looks (on in
  a newer Money's book, its actions off).
- **Loans**: an occurrence answered by a bill that pays another debt belongs to that debt, so
  a reminder whose debt is changed raises nothing about its past for the new one (the new
  debt applies from the next unanswered occurrence); a bill edit reopens its occurrence only
  when the bill's own link changes or it becomes a refund. Log bill from a month's review is
  about that month's own occurrence. The period-wide Link a bill and Log bill (one unlinked
  loan, Review loans) are about the latest month of the dates chosen. An unlinked loan (no
  bill, no reminder) needs a balance owed recorded.
- **Spending**: the linked loan bills a Cash flow month opens are a subset of the bill list
  (`App::set_lower_tab`): leaving the list ends it, the month's dates stay. "Bill added
  outside this period." sits above the page's figures (with no bill in the period, on every
  tab); a budget's month with no bill keeps its chip and Back to budgets.
- **Budgets** count from the first bill dated on or before today (`Data::first_elapsed_bill`),
  January with none: a bill dated ahead starts nothing.
- **Holdings**: Review balances heads its column with a date only when every balance shown
  was recorded on it, otherwise "Last balance" with each one's date (`Review::on`); a
  holding's page says "—" for a price it can't compare (not "Prices vary") and no share
  percentages for a group worth nothing.
- **Smaller**: the same snapshot in both Saved vs grew pickers is "Choose two different
  snapshots" (no empty interval picker); a rebuilt catalog's notice adds to the startup
  notices; set-aside numbers compare as numbers (`-10` after `-9`).
- **Left as [known limits](known-limits.md)**: a snapshot inserted between a pair with amounts by Add
  account or a price refresh asks nothing (the amounts stay in the book, come back if it is
  removed, and a later save that would remove them asks, counting them); two reminders for
  one loan can give a month two outcomes; the store doesn't itself refuse a password change
  on a newer book.

**Decided in review round 4** (2026-12-13; the same three reviewers, 9, 8 and 9.5 out of 10;
two findings, both where a debt link meets something already logged; no new saved field):

- **A debt first set on a reminder starts at its next occurrence too**
  (`Data::answered_for_another`): an occurrence answered by a bill that doesn't pay the
  reminder's debt, another debt *or none*, raises nothing for that debt. While a reminder
  has a debt its answers are always linked to it, so such a bill is from before the change.
  Giving an unlinked answering bill a debt keeps its answer (`save_bill_form`: an occurrence
  opens again only when the bill *had* a debt and it changed, or the bill became a refund).
- **Use existing says what Use this bill will do to the bill**: "This also links the bill
  to {debt}." under the question, for the bill chosen and shown, when it pays no debt yet
  (the month's review already said so).
- Review loans with one loan left says "1 loan has no linked bills."

**Decided in round 4's follow-ups** (2026-12-13; what the reviewers listed to follow, made in
one change; no new saved field, `LEVEL` stays 4):

- **Skip once's Undo** (`recurring::Status::undo`) carries the reminder, the occurrence and
  the date it was made for; `Data::unskip_reminder` refuses when that occurrence now falls
  on another date (the schedule moved). Undo goes at the next reminder action (any reminder
  dialog opening: New reminder, Repeat, Edit, Use existing, Review, Log bill) and on
  leaving Recurring bills (`set_expenses_view` to another view, so `navigate` too; choosing
  Recurring bills again keeps it); the "Skipped …" line stays on Recurring bills until
  dismissed (`App::forget_skip_undo`) and is never shown on Spending (`Status::skipped`).
- **A budget's month in a book with no bills at all** is the drill's chip, its dates and Back
  to budgets over "No bills for these dates" (Choose dates, Add bill), not the book's "No
  bills yet". Budgets with no bill dated on or before today reads "No bills logged yet"
  under Spent in place of the Through line (the spent amounts are nothing recorded). A
  month or year that hasn't begun (its first day after today) counts no bills, even one
  logged on that day, in the month, the year so far, the yearly lines and the grid
  (`Data::budget_spent`). Its row opens the bills of its first day ("Jan 1, 2027"), as a
  grid cell's does, never dates that end before they start; an empty period of one day
  reads "Home has no bills on Jan 1, 2027."
- **A Cash flow month with neither a receipt nor a bill** is four dashes (`Flow::spent_shown`;
  its row is named "No income or bills recorded", and the month's detail dashes Spent too). A
  month with bills that net to zero, or income and no bills, keeps `$0.00`. Totals are
  unchanged.
- **Update balances from a goal's page** (`App::update_balances_for_goal`) opens the form on
  Net worth as everywhere, carrying the goal (`UpdateBalances::back_to`); saved or cancelled
  (`App::close_update_balances`) it goes back to Projections, Goals, that goal (when the goal
  is still there). From anywhere else the form closes on Net worth. If no form can open (no
  active account, a newer Money's book) the goal's page stays.
- **Review months** lists every month still missing a payment: settling the month it shows
  moves it to the newest one left; it closes with the last (`settle_loan_reviews`).
- **Use an existing bill** shows three candidate rows when the window is under 700 points tall
  (five otherwise, as designed), so the question and "This also links the bill to …" stay
  above the footer at 860×560; both lines are keyed (`expenses/match/question`, `/links`).
- **Moving an answering bill to another debt** opens its occurrence again only when the new
  debt isn't the reminder's (`Data::edit_reopens`): a reminder whose debt was changed, its
  old bill brought to the new debt, keeps the answer. A reminder with no debt takes any
  positive bill, so no change of its bill's link reopens it (a refund still does).
- **FormDialog's Return hint** (↩ on the default button) is drawn only while the second action
  is there: a newer Money's book drops that action, so a read-only month's Done has none.
- **"Checking folder…"** shows for the first extra folder too, while it is looked at and not
  yet recorded (the page's Another folder line and Settings' Backups line), and still after
  going back to Settings and returning (`backups::Ui::close_page` keeps `checking`).
- **A goal's percentage rounds an exact half away from zero** (6.25% reads 6.3%), like every
  other figure in Money: the owner's call, a deliberate deviation from the handoff's shared
  half-to-even rule (`model::goals` tests pin it).
