# Life events in Projections (issue #22)

Dated deposits and withdrawals tried on top of a scenario. The rules and a worked example are in
`model/life_events.rs`, the page in `projections/life.rs`, `life_list.rs` and `life_form.rs`. The
[spec](../spec/projections.md) says what the page does.

## What is saved

- **One list for the book**, `Data::life_events`, each event with its own switch. The page puts them
  on whichever scenario is chosen, so the same plan can be tried against each. `model::LEVEL` stays 3:
  no release has had it since it was raised.
- **When is one enum** (`When::Once`, `From`, `Between`), with months and no days, and every month named
  is included. The form keeps a last month that was chosen while another way to repeat is tried.
- **Only this page uses them.** Scenarios, Goals, Overview and the rest call `Data::project`, which
  never looks at the events.

## The arithmetic

- **One engine.** `simulate` is `simulate_with` with nothing extra, and `AccountStart::step` is
  `step_with` with zero extra. With no event counting the two projections are equal to the last
  bit, which a test checks for random books.
- **When in the month:** with the scenario's own monthly amount, after that month's growth or interest.
  An event of May 2028 is in the chart's point called May 2028.
- **One sum per account and month, in whole cents**, before it reaches the engine. The order of the
  events can't change a result.
- **A projection starts from the latest snapshot, not today.** The snapshot's month and every month
  before it are taken to be in the balances. An event wholly in them doesn't count, and the row says
  why. One under way counts from the next month, and its row says so, off or on. A snapshot taken on the 1st may not have the rest of
  its month in it, but counting that month could count it twice; the form offers the next month on.
- **Past the horizon** an event isn't counted, and says it starts after the projection ends. A
  limited one that is cut short says after which month.
- **Amounts stay as entered in Today's money**, as monthly payments do. The results are converted. How
  far an account falls short is a result; what was overpaid on a debt is part of an amount entered.

## A withdrawal larger than the account

- **It counts in full, and the account goes below zero.** The engine already let an asset do that and
  grows nothing there, so there is no debt at a savings rate. Stopping at zero would make a plan that
  can't be paid for look like one that can. Taking the rest from another account would be a guess.
- **The page says so** under the headline figure (which account, and the first month) and under the
  list (how far below zero, and when that is furthest, which in Today's money can be an earlier
  month). An account already overdrawn is only
  mentioned once a withdrawal event has come out of it.

## Debts

- **A deposit is an extra payment and a withdrawal is more borrowed**, and the form and the list say it
  that way. Both keep the sign they have on net worth.
- **Once nothing is owed, payments do nothing.** That is the engine's rule for the scenario's own. The
  page says from which month, until when if more is borrowed later, when that is paid off, and how
  much of the extra payments wasn't needed in all. A third time isn't told.
- **Paying a debt off early frees its monthly payment, and Money puts it nowhere.** Once the scenario
  would have cleared the debt too, the two are level again and the difference is zero. The page says
  the money isn't added to another account; a deposit event from that month does it.
- **Borrowing on a paid-off debt starts its payments again the month after.**
- **No payoff month is given** for a debt that events change (`AccountProjection::payoff` is `None`).
  Only Scenarios shows payoffs, and it has no events.

## Accounts that can't take an event

- **Archived: not counted.** A projection holds an archived account flat and ignores its monthly
  amount, so an event on it is ignored too, and says so. Restoring the account counts it again.
- **Deleted: kept, not counted.** The event asks for another account, and the confirmation to delete
  an account says it has events. No new account is ever given the old one's id.
- **No balance in the latest snapshot:** it starts empty, as its assumptions do, and the row says so.
- **Holdings** change nothing: a projection starts from the balance.
- **A hand-edited file** with a month that isn't one, an end before the start or an amount that isn't
  above zero keeps the event, doesn't count it and says it can't be used. Two events with one id act
  as one, as [bills do](known-limits.md).

## The page

- **The next milestone is the amount Goals asks about**, a million to start, as on Scenarios' card.
  Pressing it goes to Goals, where it can be changed.
- **The scenario is chosen in the chart's heading**, "Compared with Expected". The mockup's "Change
  from" doesn't fit the chart of both net worths, and two wordings would move the picker when the
  chart is switched. The choice is the one Scenarios and Goals share.
- **The scenario is grey on this page**, in the picker, its line and its name at the line's end, and
  the plan is blue. The scenarios' own colours are blue, amber and violet, so Conservative would look
  like the plan, and Expected like event 1. The events' four colours are never blue or
  grey, which is also how an event that doesn't count looks.
- **Numbers go by first month**, and then by the order events were added. One that is off keeps its
  number and loses its marker, so the others don't change theirs.
- **Labels too close to stand apart share one** ("1, 2", "4–6"). In a crowd too wide to write out it
  is the first and last number, so one between them may be off; it has no line. Each month keeps its own line and
  dot, and the readout names what happens in it.
- **Nothing above an event moves when it is switched.** The line for an account that runs short and the
  space for the numbers are kept when they are empty, and the full sentences are under the list. The
  room those took stays until the view is left, or at the end of the page a switch would slip from
  under the pointer and a second press would switch another event.
- **Pressing an event opens it**, with Delete inside, as a goal's form has. There is no Edit button in
  the row.
- **The tabs say "Investment"** for Regular investment where the page is too narrow for the tabs and
  the horizon on one line, in every view, so the tabs don't change between views. The horizon is
  narrower there too, and then a list.
- **The heading is "Net worth in Nov 2036"**, not the mockup's "in 10 years", because the projection
  starts at the latest snapshot.
- **While amounts are hidden**, the difference has no sign or colour and never reads "Same as", and the
  lines about running short or a cleared debt are left out. An event's words ("One withdrawal from
  …") stay, as names and notes do: they are what was typed, not how it turned out.
