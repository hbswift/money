# Known limits

Found in review and left on purpose, as of December 2026. Don't report or fix one without a
reason it matters in use. Take it out of this list when it no longer holds.

- **Double-click in a grouped number:** on a digit drawn with a comma after it, it selects only
  that digit. Rune's word selection takes a drawn replacement as one unit
  ([Rune](../rune.md)).
- **Payees and income sources** fold case by lowercasing plus the exceptions in `model::payees`,
  not full Unicode folding: `µMart` with a micro sign and with a Greek mu are two payees.
- **Two bills with one id** in a hand-edited file are kept as they are (`Data::normalize` doesn't
  look), and deleting one deletes both.
- **Weekly and two-weekly charges aren't suggested as subscriptions.** Repeats are the ones
  reminders have: every 1, 2, 3, 6 or 12 months. A charge every 28 days reads as monthly.
- **A subscription whose price and billing day change at once**, or whose price goes up more than two
  and a half times after its first three charges, reads as one that stopped and another that began:
  nothing else tells it from a purchase. The old one says it has no recent bill and can be archived.
- **A snapshot inserted between two with amounts in Saved vs grew**, by Add account, a balance
  taken from holdings or a price refresh, asks nothing. The amounts stay in the book and come back
  if that snapshot is removed. A later change that would remove them asks first.
- **Two reminders for one loan**, with different payees, can give a month both a missing payment
  and a skipped note. Cash flow then stays incomplete for that month.
- **A bill moved to another month** keeps the reminder it answered (`Unsure::Elsewhere`). Removing
  its link, making it a refund or deleting it opens the reminder again.
- **A payment skipped before a reminder's debt was changed** counts as the new debt's: a skip
  records no debt.
- **A scheduled payment moved earlier and recorded** keeps its original date. If the schedule's
  frequency later lands on that date again, the payment is left out.
- **A scheduled payment moved to another month, held for a choice there and settled by an entry typed by
  hand** leaves no record of the move, so Monthly review ticks the month it was moved from.
- **A password change on a newer Money's book** isn't refused by the store itself, only by the
  screens, none of which can ask for one.
- **CSV duplicate matching requires exact amounts:** a bill typed before a tip was added has a
  different cent amount than the settled statement row, so CSV import won't flag it as a
  possible duplicate.
- **CSV Match columns with a separate Debit/Credit column:** when a statement puts one unsigned
  amount column beside a separate Debit/Credit (or Type) direction column, Match columns can't
  read direction from that second column; both kinds come in as money out and wait in To review.
