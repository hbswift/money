# Subscriptions (issue #36)

Recurring bills has two pages: **Reminders**, as it was and still the default, and
**Subscriptions**. The rules are in `model/subscriptions.rs` (what is saved, pausing),
`model/subscription_charges.rs` (which bills are one charge) and `model/subscription_report.rs`
(prices, dates, totals). The [spec](../spec/expenses.md) says what the page does.

## What the book keeps

- **One kind of record**, `Data::subscriptions`, for confirmed, archived and dismissed alike: the
  payee's name, how often, the ids of the bills it was confirmed with, the linked reminder, its
  pauses and its stage. Left out of the file when there are none. `LEVEL` stays 3.
- **Prices, history, next dates and totals are never saved.** They are worked out from the bills
  when the page shows, once per change to the book (`Caches::subscriptions`), and never elsewhere.
- A copy, a backup and a restored book have them like everything else in the file. CSV export
  doesn't list them. An imported bill joins one the same way a typed bill does.

## Which bills are one charge

- **Timing** is measured from the charge before, give or take 5 days for a month up to 15 for a
  year. Weekends, a 31st in a short month and a 30-day cycle fit. A missing month is a gap.
- **The next date** uses the day the latest charges agree on, so a Feb 28 doesn't move a 31st,
  nor a charge a few days late the one after it.
- **Amount.** The old price is looked for first. Another amount is a new price only when nothing
  at the old price came that period, it is on schedule, and it is within two and a half times the
  old one. Beside the usual charge it is an extra payment. The one exception is up to three first
  charges, however low, once the price after them repeats.
- **The old price off schedule** counts only where nothing on schedule does, so a new billing day is
  followed but a purchase at the old price doesn't undo a rise. It never makes a suggestion.
- **Checked against made-up subscriptions** whose price is known, with wandering dates, rises, missed
  months and purchases beside them: the price is right in more than 99 of 100,
  leaving out a first charge at a new price that waits to repeat (below). What is left is hard to
  tell apart, such as a date a week off in the month the price rises.
- **A payee that sells other things too** (more than two bills that don't fit) has to charge a new
  price twice before it counts. A lone amount there is more likely a purchase.
- **Not prices:** a refund or a zero bill (never a charge), an amount that goes straight back the
  next time (the early months of a low price too), one lower first charge, and up to three first
  charges at half price or less. A first half year or year at a price was a price. If the first bill
  in the book is the only one at the old price, a real rise reads as a starting price.
- **Two plans at one payee** keep their own bills: those they were confirmed with, then bills at the
  same price, then new prices. A price already charged a period apart beside a plan is another
  plan's, so one that ends doesn't take over the other's bills.
- **When two plans could take a bill,** an active plan comes before an archived or dismissed one. Of
  two active ones it goes to the plan whose charges stay closest to their dates, then to their price,
  so one that has quietly stopped takes nothing from the one going on.
- **A split bill** is one charge at its full amount.

## What is suggested

Missing a doubtful one was preferred to suggesting groceries:

- three charges, or two a year apart at one price with at most one other bill of that payee;
- at most one price change for every three charges, and for a monthly one at most a third missed;
- never when that amount is paid more often than the repeat allows, and for a monthly one among many
  other bills of the payee, four charges and no more than one missed;
- a repeat longer than a month needs none missed, most dates within three days, and few other bills
  of that payee. Visits at round prices (a barber, a café) fall in step with one by chance: in random
  books that took wrong suggestions from 3.5% of payees to about 0.1%, and missed no real one;
- still running as of the book's newest bill (not today, so a book brought up to date once a
  season still finds them);
- never a payee with any bill or reminder that pays a debt, or named as one of the book's debts.

A steady bill that isn't a subscription (rent, dues) is suggested, and Dismiss is for that.
Dismissed ones go on taking the bills that follow them, so next month's doesn't bring the
suggestion back. They are listed under **Dismissed**, where one can be suggested again.

## Whose bills they are, after edits

- **Renaming:** it goes by the name most of its known bills have. Renaming one bill takes that bill
  out. Renaming most of them, in any order, renames the subscription, and merging two payees works
  the same way. Part way through, no purchase left under the old name joins it. Once all its
  bills have one name, that is the name it is found by if they are deleted.
- **Before a bill is renamed or deleted, the bills found so far are noted** in the record. So the
  rest still say what it is when the ones it was confirmed with are gone.
- **A category** makes no difference: the badge follows the latest bill's.
- **Every bill deleted:** the subscription stays and says so. When they are imported again it finds
  them by payee and repeat.
- **A bill given a debt**, or made a refund, is no longer one of its charges.
- **The reminder deleted:** the link goes, and the page offers to add one again.
- **The reminder edited:** it stays linked only while it is for the same charge. Given a debt, or a
  payee most of the subscription's bills don't have, it loses the link as it is saved, and its form
  says so first. From then on no pause or archive reaches it, and the dates a pause had already
  passed over stay skipped. Another repeat or date is still the same charge, so it stays linked.
  A reminder stopped by archiving is resumed by hand, as any other.
- **A reminder that pays a debt is never linked**, so a pause never touches the loan checks. Add
  reminder doesn't ask for a debt.

## Pausing

- **One rule.** The pause is saved on the subscription only. `Data::reminder_state`,
  `reminder_next` and `reminder_skips` are how every screen and check reads a reminder, and there
  is no `Reminder::next` to forget it with. `Reminder::paused` is still the pause made by hand, and
  outlasts a subscription's.
- **It covers the day it is made up to the day before it resumes.** Nothing is saved for it to end.
  Past pauses are kept, so the dates in them stay skipped.
- **A reminder due before the pause comes back after it.** It was due while the subscription ran,
  so only the dates inside the pause are passed over. Skip once clears it. While the pause lasts no
  screen shows it, Calendar included.
- **A bill still to come** (dated after today) is no charge yet: it changes no price and neither
  warns nor settles a warning.
- **A bill dated on the day of the pause** is from before it, and one on the day it resumes is from
  after it. Between them it is pointed out. Once the pause is over the card still says so, until a
  later charge shows it is back to normal.
- **The reminder's own form** says it is paused with its subscription and has no Resume there. A
  next date inside the pause is refused.
- A pause can't end today or earlier. Archiving ends one.
- **Another plan's reminder is never taken.** One that has bills is linked only through a bill of the
  subscription's. One that has none is linked when it is the payee's only one that repeats as
  often and, where the payee charges for another plan too, its date fits.
- **A reminder made later for the same payee** is offered with Link reminder. Pausing or archiving
  links it too, and the dialog says it will pause or stop.
- **The Mac's clock set back:** a pause saved for a day still to come gives way to one made now, so
  there is never more than one ahead.

## Archiving

- **The end is a day from its first bill to today.** One still to come would stop it early and say it
  had ended.
- The end date offered is the last bill's. **Only bills after it are pointed out**, never one on the
  day itself, and changing the date settles a last charge that came late.
- Its reminder is paused by hand in effect, which is why restoring leaves it paused.
- At a payee with nothing else any later bill is pointed out. With other purchases or another
  subscription there, only one that continues the charge.

## Figures

- **A month** is each active, unpaused price ÷ its months, rounded once at the end. **A year** is
  the next 12 ÷ months dates, less those inside a pause, at today's price. Counting dates rather
  than days keeps it 12 for a monthly charge whatever day it is.
- **One that may have stopped still counts**, in both figures, until it is archived: a late bill
  shouldn't change the total. How many have no recent bill is said beside the figure (two charges
  missed, or one that comes once or twice a year), and the card says since when.
- **vs. a year ago** uses the price at the end of that month, or the first regular price when it
  started since. Then the card says "before" rather than naming the month.
- While amounts are hidden, what would tell a rise from a fall is hidden too: the card's title (the card is
  there whether or not a price changed), the chart and the notes beside each bill.

## Left out

- **Weekly and two-weekly repeats**, as reminders have none ([known limits](known-limits.md)).
- **Two plans at one payee at exactly the same price** look like one paid too often, and aren't
  suggested.
- **Adding one by hand** that Money didn't suggest. A reminder covers that.
