# Expenses and CSV export

**Expenses.** Bills have a date, category, amount and optional payee/note. Categories are
user-editable and each is flagged utility or not (defaults: Electricity, Gas, Water, Internet,
Phone, Trash as utilities; Housing, Insurance, Groceries, Transport, Subscriptions, Health, Other
as non-utilities). One bill (a purchase or a refund) can also be **split across two or more
categories** from the bill form's **Split** button: the Category row expands inline to category
and amount lines (using grouped `AmountField`s, excluding categories already used on another line,
prefilling newly added lines with what is left to split, and showing live remaining/over status
and the note that Money keeps one bill). Changing a split bill's total keeps its lines and waits
to save until they add up to the cent; removing lines down to one turns it back into an ordinary
bill. Overall spending, Cash flow, Payees (unfiltered), Tags (under All spending), Pays debt, and
bill counts see one bill for its full amount; category charts, Budgets, Flow, Month by category,
What changed?, Trends, the category filter, and Utilities only see each category's share (a bill
split between a utility and a non-utility adds only its utility share to Utilities only). In the
bill list, a split bill is one row showing its whole amount and split categories (`Groceries,
Household` or `Groceries, Household +1`); under a category filter or Utilities only, it shows the
share that counts with the whole amount quietly underneath (`of $120.00`). Search finds split
bills by any of their categories, reminders match when any line has the reminder's category, and
deleting a category is refused while any split line uses it. Pick a year: see total spent, the utilities-only total, a month-by-category
grid, a monthly bar chart, and year-over-year comparison per category (this year, last year,
difference). A "utilities only" filter applies to all of it. Add, edit and delete bills quickly;
adding a run of bills in a row should not require the mouse. File › Add Bill… (⌘N) closes
any open Expenses menu or popover and opens the form in the current view, keeping its
filters. From another screen it opens Spending. A bill can carry **tags** (free
text). The bill dialog's Tags field is a **chip input**: the bill's tags are chips in the
field (an "x" on each; Backspace in the empty field takes the last away); typing searches
the book's tags and lists the matches under the field, with `Create "…"` last when what is
typed is no tag yet; the arrows move in the list, and Tab or a click accepts a suggestion.
A comma commits exactly the typed text, normalizing existing tags just as paste does.
Return still saves the bill and Command-Return still adds another, taking any text not yet
a chip as a tag; Esc shuts the list before the dialog. **A tag is drawn as a chip wherever
it is named** (the bill list's column, the Tags dialog, the toolbar filter when one is
chosen). The toolbar's Tags menu ticks one or more to filter everything on the screen, as the
year and the utilities switch do (any of them by default, or all of them); one chosen tag
shows its total across all years in place of the monthly average. Tags are tidied in the
Tags dialog: rename, merge by renaming onto another, delete (the bills stay). When Spending's period has no
bill with the tags chosen and another year has, **Show all years** keeps them and shows those.

**Receipts.** A bill can have files: PDF, PNG, JPEG and HEIC, told by their content, at most 25 MB
each, kept exactly as they were added. In the bill form's Receipts section: **Attach file** (several at once),
dropping files anywhere on the form, or pasting a picture or files, also while a field has the focus (text
pastes as text). They wait in memory and belong to the bill only on Save; Cancel leaves nothing.
What can't be attached is said by name, and a file that can't be written keeps the bill and
everything typed in the form. The same file twice on one bill is refused. Each shows a small preview and its
name and opens in the **viewer**: the bill, the page at full size, Zoom in, pages, the files
beside it, Rename, Remove and Save a copy (which says it isn't encrypted). Left and Right move between files,
Page Up and Page Down between pages. A file that can't be drawn says why and can still be saved. The bill
list has a paperclip column once any bill has a receipt. Deleting a bill says how many receipts go.
**The Receipts tab**, beside Payees, takes the page and follows the period, scope, category and
tags: the total for the bills shown, with and without receipts; a card per bill with its files;
bills whose files can't be found or opened, with where Money looked; and bills that never had one,
each with Attach file (saved at once). A split bill under a category filter counts its part. **Export receipts** writes the
files shown into a folder the person chooses, named `2026-03-14 Riverside Clinic $216.04.pdf` and numbered when a name is
taken, with a CSV list of every bill that marks those with no receipt or a missing file. Nothing there is ever
replaced, and it says the files aren't encrypted. A missing folder or file changes nothing else: no error when the book opens, "Receipt
not found" where it would show, and it shows again by itself once the file is back. Pictures are covered while amounts are
hidden. In a newer Money's read-only book receipts can be looked at and saved, not changed.

**Expenses' five views** (phase 2 of item 14, What changed? from issue #24, and Trends from issue #37): a fixed row under the toolbar holds the
switch **Spending / Budgets / Recurring bills / What changed? / Trends** and the view's scope at its end (All spending
/ Utilities only; This month / This year / Grid; Reminders / Subscriptions). **Periods**: the year picker is a menu of
calendar years, **All years** (from the first bill to the last, with nothing to compare), the last 12 months, the last 12 full months, **Month** (a submenu of months
that have bills plus the current month, newest first, scrolling in small windows) and Choose
dates…; a calendar year keeps the year arithmetic; any other period shows its dates and what
changes compare ("Which dates are compared?"), every amount the full period's and only changes
over the matched windows; the chart has one bucket per month the period touches. Outside
calendar years, Month by category leaves room for each month's year and amounts. The
category stays in place when the months scroll sideways. Saving a bill outside the period
shown brings its notice into view; the notice clears once the period shown includes the bill, the
bill is deleted or another period is chosen, and Show bill selects the bill and brings its row
into view on the page and in the table. **Flow**: By
category on Spending has a **Bars / Flow** switch (session-only, never saved; Bars stays the
default). Flow takes the full width — the headline figures and By month step aside while the
bill list stays below — and draws one total on the left splitting into ribbons on the right at
one points-per-cent scale for both ends. Categories are ordered largest first (ties by name),
matched by name to Money's category icons and colours; clicking a category filters the bills
below (clearing any bill search or Linked loan bills filter while keeping period, scope and
tags, and bringing the bills' filters and first bills into view), clicking Utilities splits into
utility categories, and Escape steps back one level (returning focus to the row that opened the
category or Utilities, or reopening "More categories" if it came from there; a "Utilities only"
chosen by hand is never undone by Escape). Net-refund categories sit below the chart with
"Before net refunds" on the left and "Total spent" at the bottom; when no category has spending
left after refunds, no ribbons are drawn (its total still names any active tags). When more
categories exist than fit, the last row folds the rest and opens them as a list; tag filters
name the active tags under the total and count each matching bill once. Full keyboard navigation (Tab, arrows, Home/End, Return/Space, Escape) and
VoiceOver labels read the total and each row once while hiding the ribbons. **Payees** is a tab
beside Bills and Month by category: the period's bills grouped by payee (case and spaces
ignored, blank as "No payee"), share, spent and the matched change, a search, and a row
opening its bills under a payee chip. The blue ‹ All payees link returns to the list.
**Budgets**: a target per category per year, monthly or
yearly, carried forward until changed (never rolled over), shown for a month, the year so
far, or a grid of months, against all the year's bills. Opening a row or grid cell brings
the list heading and first matching bills into view on Spending. The blue ‹ Budgets link
or Escape brings the same row or cell back into view and restores keyboard focus if
opened from the keyboard. In Edit budgets, Save keeps every draft if an amount is
invalid. The first invalid amount gets focus, with the whole row and its error in view.
**Recurring bills**: reminders that a bill is usually logged by now (one at a time, with
Skip once, Use existing or Review, and Log bill opening the ordinary bill form
prefilled). A duplicate brings the warning and Show reminder action into view above the
fields. A reminder never counts as a bill or adds one. A **Reminders / Subscriptions** switch at
the end of the view row opens the other page; Reminders is the default.
**Subscriptions** (issue #36, [choices](../choices/subscriptions.md)): charges that repeat, found in this
book's bills when the page shows, with no network and nothing in the background. **Possible
subscriptions** lists payees charging a steady amount every month, every 2, 3 or 6 months, or every
year, with how many charges and the last one's date. **Review** shows each bill, what the price did
and a year's cost before **Confirm**; **Dismiss** stops the suggestion for good (Undo beside what was
just done, or Suggest again in the Dismissed list, which the menu reaches even with nothing confirmed). A suggestion never adds a bill, changes spending
or makes a reminder, and bills that pay a debt are never suggested. The page leads with the month's
total at current prices, how many are confirmed, paused and without a recent bill, the next 12 months' cost, and which
prices went up since a year ago. The table has each one's next date, price and change over a year;
the chosen one's card has its price history, the last change and what it makes in a year, **View
{n} bills** (each opens the bill form), and its reminder: linked when the charge has one, or **Add
reminder**, never a second. A linked reminder given a debt or another payee is no longer linked. **Pause** asks for 1, 2, 3 or 6 months or a date, and says the day it
resumes before it is confirmed; until then it stays listed as paused, nothing is due for it in
Recurring bills, Overview or Calendar, and the dates that pass are skipped. It is active again on
that day by itself, or with **Resume now** or **Change date**. **Archive** moves it to the Archived
list with the day it ended (its last bill's date, which can be changed to any day from its first bill to today) and stops its reminder;
**Restore** brings it back with the reminder still paused. A bill dated during a pause or after the
end is pointed out at the top of the page. None of these changes or deletes a bill.
**Review unusual purchases** (issue #38, [choices](../choices/unusual-purchases.md)): a button in
Spending's view row (over the bill list in a narrow window), and in the line after an import, opens a page over Spending with the period's
bills that are much larger than the ones before them, and the ones that may be entered twice. It
looks only then, on the Mac, at every bill in the period whatever Spending is filtered to, and
follows the period and any edit while it is open. Opened after an import, it keeps the period and
says how many of the bills just imported are outside it, with a button that shows their dates. **To review** lists at most 12, newest first, each
with why it is there: larger than the payee's own earlier bills, large for its category when the
payee has too few, a recurring charge that went up (with a link to Subscriptions), or the same
charge twice on one day or a few days apart. The chosen one's card has the difference, the dates and
amounts of the bills it was compared with as bars with their median, and **Edit bill** (the usual
form; a pair has one for each bill), **Hide for this payee** and **Looks right**. Nothing on the
page changes, blocks or deletes a bill. **Reviewed** has the ones marked Looks right, each with
**Review again**, and **Hidden payees**, each with **Show again**; the book remembers only those two
things. The page says how many bills had too few earlier ones to compare with, and when none could
be compared says that rather than that nothing is unusual. ‹ Spending or Escape goes back.
**What changed?**: explains which categories and payees drove the spending difference over the
same period, comparison rules, utility scope and tag filter as Spending (via shared
`model::spending::BillSelection` and `Data::window_for`), showing both matched date ranges
alongside the totals. Categories (grouping utilities under **Utilities** in All spending, or
splitting each utility category in Utilities only) are ranked by change magnitude in either
direction on a diverging bar chart around zero (decreases left in green, increases right in
red), with an **Amount / Percent** switch using the book's currency. Refunds stay in the
comparison; where a percentage would be undefined (no prior bills, prior bills netting to
zero, a prior net refund, or unchanged from zero/negative prior), plain language (`New`,
`New refund`, `Zero prior`, `Prior refund`, `Unchanged`) is shown without inventing a percent
bar. Category differences add up to the overall change to the cent, and each category's payee
differences add up to that category's. Selecting a category shows its prior and current totals,
its ranked payees, and the selected payee's individual bills (clickable to open Edit bill in
writable books; non-editable in read-only newer books; in stacked small windows, activating a
category brings its detail card into view, and growing payee/bill lists virtualize). Returning
from editing a bill or switching views keeps the selected category, payee, unit and filters.
**See trend** opens the selected category (or Utilities) or payee in **Trends**, keeping the
current period, scope, tags, and What changed?'s selection on return.
**Trends**: explores monthly spending over time for a selected category (including combined
Utilities under All spending) or payee using the exact same period picker, comparison rules,
utility scope and tag filter as Spending and What changed? (`model::spending::BillSelection`,
`Data::window_for`, and `model::payees::key`). **By category / By payee** sits beside the
category or payee picker so the five-tab view row and scope switch still fit on one line at
860×560 with the sidebar open. The headline strip shows the full total (with matched
prior-period comparison), bill count (vs. prior count), and average bill (with prior average
and median when at least 3 bills exist, noting refunds when present) so price changes can be
told apart from more visits. The monthly bar chart plots monthly totals (refunds included,
negative net months drawn downward below zero) with a 3-month rolling average line over 3
consecutive whole calendar months with records (using earlier recorded months before the
chosen period when available, drawing no point where fewer than 3 consecutive complete months
exist or on incomplete, gap, or before-records months), like-for-like prior-year tick marks,
a fixed-height hover preview line above the chart, and distinct marks for incomplete months
and gaps in the records. Long histories scroll horizontally to reveal the selected month.
Selecting a month (by click or keyboard) reveals the exact bills behind that point (summing to
the point to the cent; clickable to Edit bill in writable books, non-editable in read-only
newer books; virtualized above 10 bills), alongside a payee breakdown (for a category) or
category breakdown (for a payee) with bill counts, average bills, totals, matched changes, and
a **View {n} bills** jump to Spending's Bills tab. Opening Trends from a **See trend** link on
What changed? or Spending (category filter or payee drill, shown when that subject has bills
in the current or prior window) adds a blue back link and lets Escape restore the origin's
selection, period, scope, tags, and drill. **Pays debt**: a bill (and a
reminder) may say which mortgage, loan or other debt it pays; the bill counts in spending
in full as ever, and the link is what cash flow's loan checks read. **Export CSV** beside
the filters exports the list's bills; while privacy mode is on, its preview is masked and the
dialog warns that the exported CSV file still contains the full figures.

**CSV import.** User-chosen CSV statements are read locally on the Mac, never from a bank
connection, and nothing is added to the book until confirmed in **Review and post**. Both
**Import CSV** (immediately left of **Export CSV** on Spending, kept together at every width,
and offered alongside **Add bill** in an empty book, an empty year, or an empty date range) and
**File › Import Transactions…** (from any screen, plus Go To) open **Choose CSV files**. Both
are disabled in a read-only newer-format book and refused while a book is locked.

- **Choose CSV files & Match columns:** pick one or more `.csv` files or drop them on the
  dialog (read off the UI thread with per-request ids so cancelled pickers ignore late replies;
  a second drop while the first batch is still reading is refused with a message so the first
  files are never lost; 20 MiB per-file limit; file names and contents are never written to the
  log). Files with no heading row (first record holding both a valid date and a valid amount)
  are refused with a plain message. Chase credit card, Chase checking and American Express
  (recognised only when more than half of rows carry an Amex mark and dates read as
  month/day/year; placing such a file on a non-Amex account with its own columns uses those
  columns) open directly (Chase credit refunds follow Chase's positive-credit sign convention);
  any other CSV uses its matched account's saved column mapping when one exists and matches the
  file's date order, or opens **Match columns** (including when the file's dates unambiguously
  contradict a saved date order, showing Date order with the file's own order chosen and storing
  that answer on the file while leaving the account's saved columns alone), asking for Date,
  Payee, one signed Amount column (starting on **Charges are negative** for checking and
  savings) or separate Money out / Money in columns, optional Category, and Date order when
  ambiguous or contradicted, with a live three-row preview. Each source account remembers every
  layout it has had (built-ins and per-signature mappings, so mapping an odd export never
  overwrites `AmexCredit`), and **Change columns** in the picker's preview (offered only once
  the file's account is confirmed) adjusts the account's mapping for every file assigned to it.
  The picker's main button says **Review transactions** until a confirmed unfamiliar file needs
  **Match columns**. Editing a new account's name or kind, choosing an account, or confirming
  makes it yours and is never undone; Back keeps the file selection, and Cancel or Escape
  creates no accounts, mappings or drafts. Whenever a new account's kind is only a guess
  (neither layout nor file name names it), the picker asks with the **Account kind** control in
  view. Each new file shows its bank/account control filled in with Money's suggestion, row
  count, a sample transaction (preferring a purchase over a transfer or card payment, and
  labelling transfers as Transfer), and any unreadable-row errors. Source accounts match in
  strict order: same last four digits and same kind (or exact saved layout when an unfamiliar
  file's kind isn't known—digits alone ask), rows overlapping previously handled rows or the
  open draft (re-suggested only for the mapped file after Match columns unless the person chose,
  edited or confirmed its account), then same layout (including Amex's exact headings matching
  symmetrically whichever side is unfamiliar; always asking for confirmation). Review never
  opens on an unconfirmed file. Replacing an export in the picker (unticking the old file and
  adding a new one) applies the final file selection in one step so choices on shared rows
  survive, and removing the last file of a filtered account resets the account filter.
- **Import transactions (review page):** a screen of its own reached from Expenses (`‹ Expenses`,
  `Back to Expenses`, Escape, and Discard from review all land on Spending where the Saved draft
  strip lives, and ⌘N leaves review to open the bill form on Spending), with `{n} files` and `Rules` in the toolbar, a fixed view row (**Transactions**
  and **Merchants**) with an account filter at its trailing edge, status tabs (`All
  transactions`, `Ready`, `To review`, `Skipped`) with each count beside its label and an
  underline on the active filter. Counts follow the account filter. The page includes a
  quiet notice when overlapping files of one account had rows counted once (on short windows,
  multiple notices combine into one compact banner so row actions stay above the footer), and a
  sticky footer that always totals the whole import (`Spending to add`, `Income to add`, `Save
  draft`, `Next to review`, and `Review and post`, disabled with a reason while anything is `To
  review` or nothing new can post). On `Layout::wide()` windows (≥ 1850 pt), Transactions
  places the row detail card beside the table as a right-hand inspector; smaller windows pin it
  beneath the table (keeping header and action buttons pinned while only the fields scroll on
  short windows like 860×560). Posting, discarding, or opening another book resets all review
  state (keeping only the post-summary banner after posting).
- **Reviewing rows & bulk actions:** purchases and refunds start `Ready` when matched by a
  saved merchant rule, consistent past payee (leaving out split bills, checks, and payment
  services: Venmo, PayPal, Zelle, Cash App, including punctuated forms like `VENMO*NAME`), or
  bank category, or `To review` (`Confirm`, `Compare`, `Income?`). With no suggestion, Category shows "Choose
  category" and Apply is disabled (Money never invents a fallback category; Add as bill on a
  transfer asks for a category too). Selecting a row opens its detail card with original bank
  description, explanation, and aligned label/value rows: `Category` (with `Split` on one
  purchase or refund row at a time — never in bulk and never saving a merchant rule; opening the
  **Split purchase** / **Split refund** modal dialog where **Save unfinished** keeps an incomplete
  split in the saved draft under `To review` / `Finish split` and blocks posting until it adds up,
  while matching and re-import still use the row's whole amount — and `Remember in {book}`
  beside it — saving a rule for future imports only, never changing other rows in this one;
  ticked without Apply it clears when the row changes, and otherwise reflects the draft's
  pending rules; unticking or removing in Rules clears it), `Pays debt` (shown for
  checking/savings rows, rows with a suggested debt, or any row carrying a debt decision even
  if deleted or archived so it can always be cleared), and `Tags` chip input (`TagsDraft`,
  committing any typed single-row or bulk text whenever selection changes, details close, an
  action runs, the review page closes, or the app saves before quitting, locking or switching
  books), plus pinned actions (`Just this one` / `Apply to {n} in view` when multiple rows share
  the merchant in view). Picking a category without applying yet survives Pays debt and tag
  edits; selection moves to the next `To review` row only when the row was `To review` and the
  action settled it. Restoring a skipped row brings back what was chosen before the skip, and
  rows with a reversible choice (`Add as refund`, `Add separately`, `Confirm income`, or
  transfer/duplicate overrides) offer **Undo** (also after Skip and Restore). Shift/Command
  clicks and keyboard selection open a quiet multi-row bar for category, tags (applied only to
  purchase/refund rows; deposits never take tags) and `Skip`. Possible duplicates (`Compare`)
  show all matching bills in the book with `Use existing` or `Add separately` (refreshing the
  category control immediately), and chosen bills or receipts are re-checked against
  earlier-import exclusions on every recompute so adding a fuller file that brings back the
  original row returns the match to `To review`; deposits (`Income?`) match existing receipts,
  held schedule matches (never settling `KeepOne` against a receipt from an earlier import, and
  excluding scheduled slots and their receipts already used by an earlier import) and upcoming
  scheduled payments so income is never counted twice, keep their `+` sign and income colour in
  every state treated as income, and also offer **Add as refund** (a negative bill asking for a
  category); internal card payments and account transfers pair automatically (never taking a
  decided row, a check, a payment service, or an unmarked credit card charge) and show both
  sides via `Show both sides` while staying out of spending and income. **Merchants** groups
  purchases and refunds by merchant (showing `Refund` / `{n} refunds` when a merchant has only
  refunds, with inline expand up to 60 groups and a virtualized list with a bounded scrolling
  expanded card above that) and places compares, deposits, transfers (summing pairs once) and
  duplicates under **Other activity**. **Rules** lists saved and pending merchant rules and lets
  any rule be removed.
  Escape steps back one layer at a time (tag list, field focus, multi-select, detail card,
  status filter, account filter, then back to Expenses keeping the draft).
- **Row errors, drafts & posting:** unreadable CSV rows are stored with their file in the
  draft (`line`, `field`, `reason` — never raw cell contents), counting distinct bad lines per
  file while listing every reason, so the warning banner, `View errors` list, and posting note
  survive a restart and disappear if that file is removed. **Save draft** keeps the draft and
  every decision in the book across restarts and shows a **Saved draft** strip on Spending
  (both with bills and on empty years or empty date ranges, recomputed automatically when the
  book changes) with `Resume review` or confirmed `Discard`. **Review and post** lists exact
  counts and totals (`bills`, `refunds`, `Change in spending`, `Income`, `skipped`, `merchant
  rules to save`), any scheduled payments it will record or settle, and any hand-typed **Saved
  vs grew** entries that linked debt bills will replace (worded via `link_question` so
  confirming agrees to them). Posting is atomic and verifies the confirmed preview: if the book
  changed while the draft was open, affected rows return to `To review` with a recheck banner
  (or if only the totals changed, the dialog stays open showing the updated summary) instead of
  posting anything different from what was confirmed; otherwise posting records bills, refunds,
  receipts, merchant rules and handled fingerprints, clears the draft, and returns to Spending
  with a summary line. Re-importing already-posted files skips every handled row (`Nothing new
  in these files`, with `Add separately` per row).

**CSV export** (bills or snapshots). One open book, one dataset, the period
and the list's filters, optional tags and notes, a note that anyone with the file
can read it (amber in a book with a password), a preview, the Mac's save panel, then a UTF-8 file with
CRLF ends, ISO dates, plain signed amounts and the formula guard. Split bills export as one row
per matching category part so spreadsheet category sums and overall totals both agree (and the
dialog says so whenever a split bill is included, showing both bill and row counts when they
differ); unsplit
bills export unchanged. **Snapshots** are one row
per recorded balance (`Date, Account, Kind, Balance ({code})`, optionally `Snapshot note`),
newest snapshot first and the book's account order within it, archived accounts included,
nothing invented for a balance not recorded; a debt's cell is what was owed, so a credit is
negative ("A negative debt balance is a credit."). Bills and Snapshots each keep their own
period and options while the dialog is open; File › Export CSV… on Net worth starts on
Snapshots.
