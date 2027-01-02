# Monthly review (issue #26)

A page over Overview for a calendar month: what it came to, what is still open in it, why net worth
moved, and a note. The rules are in `model/monthly_review.rs`; the page is `overview/review.rs`, its
rows `review_rows.rs`, and what its buttons do `review_actions.rs`. The [spec](../spec/overview.md)
says what it shows.

## What is saved

- **A note and the day it was finished, per month**, in `Data::reviewed_months`, left out of the file
  when empty. An entry goes when it has neither. `model::LEVEL` stays 3: no release has had it since it
  was raised.
- **Everything else is worked out when the page shows**, by the functions the other screens use, so a
  figure can't differ from Cash flow's or Net worth's. Nothing says a row was opened.
- **Finishing is a date and no more.** It locks, posts and hides nothing, can be done with work still
  open, and is taken back with Reopen review. A month changed afterwards shows as it is now, with its
  finish beside it. Money doesn't say that it changed: it has no copy to compare with.
- **Copies of a book** (an import, a backup, Export a copy) carry both, as they are in its file. **CSV
  export leaves them out**: it has bills and snapshots. Another currency changes nothing in them.
- **A hand-edited file.** Two entries for a month become one, with both notes and the later finish, and
  an entry dated inside a month is that month's. A month that doesn't exist is damage, as any impossible
  date is in a book ([data](../data.md)). One still to come is kept, and shows when it comes.
- **A newer Money's book** shows its note and its rows, and has no Finish review, no Edit note and no
  form to open.

## Which months

- **It opens on the last month that is over**, each time.
- **The menu goes from this month back to the first with a bill, income or balances**, with the empty
  months between, since a month with nothing in it is worth seeing. It goes back fifty years at most.
- **This month can be read and noted, "so far", and not finished.** It is read up to today, and only
  asks for what is already due. Part of a month isn't compared with the whole month before.
- **A month still to come isn't offered.** Calendar has what is scheduled.

## What is unfinished, and what is only worth a look

Each row has one of three marks, and one button.

- **Amber: the records show it is open.** It counts in "3 of 5 done".
- **A tick: the records show nothing is left.** It can't be ticked by hand or by opening it.
- **Neither: nothing could say it is done**, so it isn't counted. Spending changes and goals are always
  this. So are income in a month with nothing scheduled, and bills in a month with no reminder: entries
  typed by hand don't say whether there are more to come. The mockup ticked that income.

A row shows only where it applies. A book without loans, schedules, goals or accounts has no row for them.

| Row | Open | Ticked |
| --- | --- | --- |
| CSV import | the draft has rows dated in the month still to add or review | never: it goes once they are added or skipped |
| Bills and reminders | a reminder due in the month isn't answered | those due in it are all answered or skipped |
| Loan payments | a loan is known to be missing its payment, by Cash flow's rule | its payments are logged, or skipped, paused or paid in another month, and no loan is without any linked bill |
| Income | a scheduled payment may already be recorded, or wasn't recorded | every scheduled payment in it is settled |
| Balances | none stand for the month's end, or an account recorded before is missing | the snapshot there has them all |

**Whose month a thing is:**

- **The month it was due in**, whenever it was dealt with. A September bill logged in October answers
  September's reminder, and counts in October's spending, where it is dated.
- **Paused reminders are never open**, by hand or with a subscription ([subscriptions](subscriptions.md)).
  A skipped one is answered.
- **A scheduled payment moved to another month** is that month's. It doesn't tick the one it was moved from.
- **A loan's reminder in a month its payment is missing** is only the loan's row, not two things to do.
- **A CSV draft is in each month its rows are in.** Rows already in the book, or skipped, don't count.
  Its dates are the statement's, so a file from September to November is in three reviews.

## Which two snapshots stand for a month

The owner's question was what "last month" means after a while without updating balances. Settled on
2 January 2027:

- **The review is of a calendar month**, never the last 30 days. Income, spent and kept count what is
  dated in it, and never depend on snapshots.
- **The net worth change is between the snapshot nearest the month's first day and the one nearest its
  last**, before or after, each **at most 16 days away** (`NEAR_DAYS`). Updating on the 1st, at the end
  of each month or in the middle of it all work. Both dates are always with the figure.
- **On a tie, the one inside the month.**
- **They are at least 20 days apart** (`APART_DAYS`). Oct 1 and Oct 16 are each near an end of October,
  and say what half of it did. So it is the closest *pair* that far apart that is looked for, which is the
  nearest to each day whenever those are. Someone who updates on the 15th has Nov 15 nearest both ends of
  November, and gets Nov 15 to Dec 15. Updating weekly, or once a month on any day, always has such a pair,
  February included.
- **Without a pair, a snapshot stands for an end only if the other end could still be 20 days from it.**
  One from the middle of the month, the 13th to the 20th or so, stands for neither: balances for the 1st
  before or after it would still not give a change, so the page asks for both. Balances never have a tick
  there for a snapshot that the change says isn't near the end.
- **With none that near one of them there is no change for the month**: no figure, no zero, and no
  change over several months in its place. The page says which day has no balances near it ("No balances
  near Oct 1 or Oct 31"), names the nearest recorded on each side, and offers Update balances. "Why net
  worth fell" isn't there without them. The rest is as usual, and the month can be finished.
- **An account missing from one of the two** leaves the change incomplete, and it says so. It is Net
  worth's own figure for those snapshots, and a missing balance is never filled in. One missing only from a
  snapshot between them is in the change, so that is whole; only why it moved can't be said.
- **Balances dated after today wait for their day**, as after the clock is put back. This month is then the
  latest that shows.
- Several snapshots in a month: the ones nearest its ends. Those between are where Saved vs grew has its
  amounts.

**Update balances from the page.** Up to 16 days after the month it is the usual form, on today, as
today's balances stand for the month's end. Later they wouldn't, and the form's usual amounts, the
latest ones, aren't that day's. So it starts on the first day after the month (a snapshot is the
opening of its date), or on the month's first day when that is what is missing, **with every amount
empty** and the balances before it beside them. What is left empty isn't recorded. The first balances of
a book are asked for the same way. Halfway
through this month today's would stand for neither end, so its first day is asked for. Once that has
balances there is no button there: the end is still to come.

## Why net worth moved

- **Saved vs grew's sums, and one sentence that only says what they show**: whether deposits and
  payments, or growth and costs, came to more. The mockup's "drop in investment values" names a cause
  that growth and costs together don't show.
- **Where money in and out isn't entered** it says for how many accounts, and gives their part as Not
  explained. With none entered it says it can't say why, and gives no sums of zero.
- **Kept and the net worth change can differ.** One line says what each is, and no reason for the gap.
- **Spending changes** has the month before and the same month a year before. The second is what its
  button opens, as What changed? compares years. Without one the button opens that month's spending.
- **Goals say where they stand now**, with the date, so they are only on this month and the last one.
  While amounts are hidden it is only how many there are: the one that is named is the nearest to its target.

## Out and back

- **A form opens over the page.** **A view opens its own screen**, with a blue way back ("‹ October
  review") before its title, and Escape as the last step. Either way the month, the place on the page
  and the focus are as they were. When the row has gone, as a posted draft's has, the focus is on the first.
- **What the button opened goes back in one press**: the month's bills, its income, the import. A filter
  or an account opened since goes first, and so does the card of the draft's first transaction, which is
  open from the start.
- **It sets aside that screen's own dates and filters**, and they are back on leaving, as with a Cash flow
  month's bills: the two dates compared on Net worth, and which reminders and schedules were listed, too.
  A tab stays the one that was opened, as with Go to. Reminders opens
  on the active ones, as those are what is open. A CSV draft opens on all its rows, and stays on them.
- **The sidebar, the menu and Go to end it**, also when they name the screen it opened. They go where they
  say, and ⌘1 is Overview itself.
- **The way back from a CSV import is to the review**, not to Expenses, where the person didn't come from.
  The same goes for the button of "Draft saved", which says so.

## The note

- **500 characters, with its own line breaks.** Blank space around it is trimmed. A paste is cut to what fits.
- **It is kept however it is left**: Done, Escape, another month or screen, locking, another book,
  quitting. There is no Cancel, as there is nothing to lose. Undo works while it is being written.
- **Emptying it removes it.** There is no question to answer first.
- It stays in view while amounts are hidden, as notes do everywhere ([privacy mode](privacy-mode.md)).

## The way in

- **One link under Overview's three figures**, and Go to. It has no count, badge or reminder, and it
  doesn't say a month is waiting.
- It isn't in the month section's heading, as that section isn't there in a month with nothing to say.
