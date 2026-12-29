# Expenses and CSV export

**Expenses.** Bills have a date, category, amount and optional payee/note. Categories are
user-editable and each is flagged utility or not (defaults: Electricity, Gas, Water, Internet,
Phone, Trash as utilities; Housing, Insurance, Groceries, Transport, Subscriptions, Health, Other
as non-utilities). Pick a year: see total spent, the utilities-only total, a month-by-category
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
Tags dialog: rename, merge by renaming onto another, delete (the bills stay).

**Expenses' three views** (phase 2 of item 14): a fixed row under the toolbar holds the
switch **Spending / Budgets / Recurring bills** and the view's scope at its end (All spending
/ Utilities only; This month / This year / Grid). **Periods**: the year picker is a menu of
calendar years, the last 12 months, the last 12 full months, **Month** (a submenu of months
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
fields. A reminder never counts as a bill or adds one. **Pays debt**: a bill (and a
reminder) may say which mortgage, loan or other debt it pays; the bill counts in spending
in full as ever, and the link is what cash flow's loan checks read. **Export CSV** beside
the filters exports the list's bills.

**CSV export** (bills or snapshots). One open book, one dataset, the period
and the list's filters, optional tags and notes, a note that anyone with the file
can read it (amber in a book with a password), a preview, the Mac's save panel, then a UTF-8 file with
CRLF ends, ISO dates, plain signed amounts and the formula guard. **Snapshots** are one row
per recorded balance (`Date, Account, Kind, Balance ({code})`, optionally `Snapshot note`),
newest snapshot first and the book's account order within it, archived accounts included,
nothing invented for a balance not recorded; a debt's cell is what was owed, so a credit is
negative ("A negative debt balance is a credit."). Bills and Snapshots each keep their own
period and options while the dialog is open; File › Export CSV… on Net worth starts on
Snapshots.
