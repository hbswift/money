# Saved forecasts (issue #42)

A scenario's projection kept as it was, and how close later snapshots came. The rules are in
`model/projection_saved.rs` and `model/projection_compare.rs`, the page in `projections/saved.rs`,
`saved_table.rs`, `saved_page.rs` and `saved_form.rs`. The [spec](../spec/projections.md) says what
the page does.

## What is saved

- **The inputs, not the path** (`Data::forecasts`): the day it was saved, the snapshot's date, the
  scenario's name, the horizon, the inflation rate, and each account's name, kind, starting balance,
  rate and monthly amount. They are what Saved assumptions has to show years later, and the path
  follows from them through the one engine. Eleven accounts take about 2 KB in the file; their monthly
  balances over ten years would be some 25 KB, and forty years four times that.
- **The engine is pinned.** Inputs are only as fixed as the arithmetic, so
  `the_engine_still_says_what_old_forecasts_said` holds eight kinds of account to the cent, worked out
  in exact decimals elsewhere. A change that breaks it has to keep the old arithmetic for forecasts
  already saved. Its figures aren't to be edited.
- **Nothing live is read.** Names and kinds are copies. An account's id only says which recorded
  balance to set beside it, and no new account is ever given the id of one that has gone. A test
  edits and deletes everything else in a book and finds the forecast the same.
- **Every active account is kept**, one with no balance too ("Not recorded" under Saved
  assumptions). It is forecast from nothing, and has a row even when nothing was to be paid into
  it: leaving it out would tell, while amounts are hidden, that the monthly amount was zero. An
  archived account is kept whenever the snapshot has a balance for it, zero included, for the same reason.
- **The scenario alone.** Life events aren't in it, and the form says so, with how many are on.
- **Only the name can change.** It is optional: without one a forecast goes by its day, "Saved Nov 1,
  2025", and a second that day is "(2)". Two can't share a name, one it goes by included. Saving twice a day keeps both: one
  may be of another scenario, and replacing one would change a forecast.
- **`model::LEVEL` stays 3**: no release has had it since it was raised.
- **Copies of a book** (a duplicate, an import, a backup) carry them: they are in the book's file.
  Amounts take the book's symbol when its currency is changed, as its snapshots do.

## Dates

- **A day between two forecast months is read off the straight line joining them**, by days, for each
  account, to the cent. The chart draws those lines, and the headline and the table read the same
  figure. Month 2 from Nov 17 is Jan 17. From Dec 31 it is the last of February.
- **Snapshots from the first day through the last are compared**, every one, however many a month
  has. One before the start is left out. Ones after the end are counted in a note and not compared:
  the forecast says nothing about them.
- **Nothing is made up between snapshots.** The recorded line only joins them. Where the next is two
  months or more later the join is faint, and a note says so.
- **The starting snapshot is read live like any other**, and only for the recorded line. If its
  balances were changed or it was deleted, a note says so and the forecast still starts from its own.
- **The page is for the latest date it covers** until another is pressed on the chart or chosen after
  "on". The list is there for the keyboard and for dates too close to press. The first day can be
  chosen too.

## Accounts that can't be compared

- **The recorded side is Net worth's own figure for the snapshot.** An account left out of it isn't
  counted there, so the whole of its forecast is in the difference here. Leaving it out of both sides
  would give totals found nowhere else in the app.
- **So they are named**, as accounts that "can't be compared": in a line under the headline (one name,
  or how many) that also says how far the others are from the forecast, in their group, and in a note
  under the table that gives each one's reason. The headline can be mostly about them, so the
  figure for the others is beside it. Not recorded,
  archived, no longer in the book, not in the forecast, and moved between assets and debts are told
  apart. One with nothing on its only side, such as a loan paid off as planned, changes nothing and
  isn't mentioned.
- **The sentence is then about the accounts that can be compared**, and says so: "Cash came to less" isn't
  known of an account nobody recorded. A group with one of them is "the rest of Cash" there, as its
  figure isn't its row's.
- **An account stays in the group it was forecast in**, whatever its kind is now, and is called what it
  is called now ("Forecast as …" has the old name). One that went from asset to debt is a row on
  each side, or a balance owed would be added up with assets.

## What made the difference

- **The groups are** Cash, Investments and retirement (with crypto), Property and vehicles, Other
  assets, and Liabilities. Each opens to its accounts; Escape closes them.
- **The rows add up to the difference to the cent**, which a test checks for random books. The
  forecast's total is its accounts' rounded balances added up, so it can be a cent or two from the
  scenario's own. Whole units on screen can be one apart.
- **Owing more than forecast is a minus.** The column is the effect on net worth.
- **No cause is given.** A balance can't tell growth from a deposit, so the words are "more than
  forecast" and "less than forecast". Saved vs grew has what was paid in.
- **The sentence** names the group that went furthest the way net worth did, and the furthest the
  other way, which can be the larger of the two when several small ones add up against it.
- **A percentage is left out** when the forecast is zero or below, when what was recorded is below
  zero, and from ten times the forecast: "1,666 times above" says nothing. Under 0.1% it says so.

## Today's money

- **Today is the latest snapshot's date**, as in the other views, so the latest figures are the ones
  Net worth has and earlier ones are raised to match. Both sides of a date are always converted
  together.
- **The rate is the one saved with the forecast.** With the book's, editing inflation would redraw an
  old forecast. So the rate can't be edited here, and the line beside the switch says which money and
  which rate.
- **With it off**, both sides of a date are in that date's money.

## The page

- **The scenario and the horizon are in the form**, starting from the ones the other views show. The
  mockup has the scenario beside the title, but this view isn't of a live scenario.
- **The forecast is grey and dashed**, as the scenario is in Life events, and what was recorded blue.
- **The line for accounts that can't be compared has its room kept**, so choosing another date on the chart
  doesn't move it.
- **The five tabs** keep "Investment" in a narrow page, and the horizon is a list there. Beside the
  widest sidebar in the smallest window the last one says "Saved", or the list would go to a second line. The picker
  says "Nov 1, 2025" without "Saved".
- **While amounts are hidden**, it reads "Compared with forecast on", with no sign, colour, percentage
  or sentence. Accounts that can't be compared are all named then, or leaving one out would say it holds nothing.
  That the starting balances were changed isn't said either.
- **A hand-edited file** with an account named twice counts its balance once. Two forecasts with one id
  act as one, as [bills do](known-limits.md).
