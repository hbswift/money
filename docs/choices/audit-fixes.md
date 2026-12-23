# The audit's fixes and their reviews

**Decided fixing the audit's findings** (14 December 2026; two audits of the file layer and
of the arithmetic, every finding verified and covered by a test that failed before; the
three owner calls of the same day are in [decisions](../decisions.md) and the [spec](../spec/); `LEVEL` is 5):

- **Retirement's earliest age**: someone already past their typed age retires now whatever
  the move and bounds neither end of the search, in the ages reported too (`retire::answer`;
  review round 1 of the audit fixes made that hold for a later answer; review round 2 made
  each person move until they reach now, and someone exactly at their age is held at now
  too while anyone's is still ahead). The answer is each person's age (`Answer::earliest: Option<Vec<u32>>`, never
  below their age now, `retire::retire_ages`), compared with the ages the plan as asked
  retires them at (`Answer::asked_ages`), never with the typed ages; Try sets exactly those
  ages. The verdict names a partner past their age "now (at 67)", and the line under it says
  the typed age has passed ("Your partner's…", "Your…", "Both ages…").
- **A goal's target month more than 480 months after the latest snapshot** (a snapshot
  deleted or moved back after the goal was set) is *said*, not worked out: Money projects 40
  years (`Status::beyond`). The list reads "Target past 40 years" (plain, in its date order);
  the goal's page heads its columns with the last month projected ("In Nov 2065", "Gap at the
  end") and says the target month is more than 40 years after the latest snapshot.
- **Gaps under half a unit** are written to the cent ("$0.30 above target"), never "$0 short"
  (`projections::goals::gap_amount`); the goal page already wrote cents.
- **Overview's spending and utilities tiles** count bills from January 1 through today (the
  headline, its spoken label, the month bars and the average's "nothing logged" test), as
  the comparison beside them does (`Figure::to_date`, `Data::monthly_totals_to_date`). The
  recommendation in the brief; Budgets and Cash flow already left dates that haven't come out.
- **Set budgets' "In {year}"** for the current, unfinished year counts bills through today,
  monthly over the months elapsed (today's month whole, from the first tracked month), and
  yearly as the year so far; a finished year is unchanged; a year that hasn't begun has none.
- **Money::parse** refuses a sign inside brackets ("(-50)", "(−$50.25)", "(+5)") as Invalid.
- **The payslip's Each payday column** shares gross less take-home over the rows by the
  largest remainder (`model::payday`): take-home per payday is still `round(take-home ÷ n)`,
  which every screen states.
- **A debt's holdings**: `Data::holdings_of` gives none for an account that is now a debt, so
  no figure counts them (its page, allocations, the one-button fix, the price time, the
  known cost Retirement reads); Holdings across accounts and a refresh already skipped debts.
- **Short money labels** (`format_compact`) round in integers, half away from zero, roll a
  figure that rounds to a thousand of its unit into the next (`$999,950` is `$1M`, `$999.99`
  is `$1K`), and never write `−$0`; Holdings' ring centre (`portfolio::ring_centre`) and Cash
  flow's Kept (a minus only when the figure shown isn't `$0`) follow; a compact change that
  rounds to nothing has no `+`.
- **Joint returns** (`model::pay_joint`): the first of the two in the book takes the rounded
  share, the second the rest; a partner with no salary that year makes the return the
  earner's alone (100%). A payslip row of a joint return reads "2026 table · joint, 59.6%",
  and its accessible name gives the couple's tax and the partner. The disclosure under the
  payslip says the couple's tax is worked out together and this person's share shown.
- **Retirement's cost basis**: an account's known cost is its holdings' costs, each at most
  its value, the whole at most the balance in the latest snapshot (`Data::known_cost`); a
  contribution adds to it every month, a negative monthly amount (only a file) takes its share
  of the grown balance out; at retirement an account below zero adds neither value nor basis.
- **A starting amount** is left out of the file while zero; the example shows only with
  neither amount; the year-zero point of the chart is the starting amount.
- **File layer**: a folder sync after every publish, failures logged ("couldn't sync the
  folder after writing: …", the folder and the error) by the store's thread, which collects
  them from every thread (`write::take_unsynced`; at most 32 kept between looks); one balance per account in a snapshot; `folder::claim_free` claims a
  set-aside or `money.json.before-books` name with the exclusive rename, trying the next name
  when one appears meanwhile; Retirement floors each account at zero when pooling;
  `Money::change_ratio` subtracts in `i128`.
- **Not verified on a Mac**: whether a directory's `sync_all` (Rust's `F_FULLFSYNC` on
  macOS) succeeds on APFS and on network or FAT volumes; a failure is only logged.

**Decided in review round 1 of the audit fixes** (15 December 2026; three outside reviews;
every change covered by a test that failed before it; no new saved field, `LEVEL` stays 5):

- **Ids: counting is made safe instead of files refused.** The 2^53 rule set a newer
  Money's book aside and made a book at or just under it fail every save's read-back (any
  threshold has that edge). It is gone (`MAX_ID`, `highest_id`): any id a file holds opens,
  and `Data::new_id` hands out the largest free id once it can't count on ([data](../data.md), ids).
- **A couple's earliest age**: those not yet past their typed age move; while anyone does,
  someone already past theirs is held at their age now for every shift: in the search's
  lower bound, its upper bound (`MAX_RETIRE_AGE` less the movers' ages only), the ages
  reported, the sentence and what Try sets ("…13 years later, at 78, with your partner
  retiring now (at 67)", Try 78 & 67). Only with everyone past do all move
  (`retire::retire_ages`). (Review round 2 replaced the rule for someone exactly at their
  age: see below.)
- **Retirement's known cost** is counted against each account's balance in the latest
  snapshot, the one the plan starts from (`Data::known_cost`), so the page's line and the
  pots' basis are one figure: an account that snapshot doesn't record has no known cost. A
  negative monthly amount takes `|m| ÷ the grown balance` of the basis, as `AccountStart::step`
  grows first.
- **A starting amount** in A regular investment grows by the compounding alone,
  `(1 + r)^years` or `(1 + r/12)^(12 × years)`, whatever the cadence (it differed by a cent
  between weekly and monthly); the chart, the table and today's money read the same figure.
- **The joint-return wording**: with one state on a person's pay alone the notes say federal
  tax is the joint return's "after the standard deduction" (the state's own allowances only
  when the state is on the return too), the state note says "{partner} has no state set"
  when the partner has none, and the line under the payslip says "Money works out federal
  income tax on … as one joint return …; Oregon income tax is on Alex's pay alone."
- **The payday column** takes its rows in the payslip's order (before-tax lines, worked-out
  taxes, typed taxes, after-tax lines, each kind as entered), so a tie for a cent goes to the
  row shown higher.
- **Holdings across accounts**: the tab's grouping control and Add holding show only when
  the body has something to show (`Data::has_portfolio`: a holding of an active asset
  account), never over "No holdings yet".
- **An amount that reads "$0" as shown** (under half a unit, whole or compact) has no gain or
  loss colour: muted for a change or a muted figure, the ordinary ink for a plain one
  (`MoneyText::ink`).
- **Folder syncs**: a case-only rename (`folder::rename_case`) and a catalog put back after a
  failed save sync their folder too. A test-only record of synced folders
  (`write::take_synced_under`) shows that saving a book, a new book, a rename, a backup copy
  and the catalog each sync the folder they publish into; the set-aside test meets a dangling
  link at the first name, which only the exclusive rename keeps.
- **Not reachable here**: the case-insensitive branch of `folder::rename` (this host's disk
  is case-sensitive); its step, `rename_case`, is tested directly.

**Decided in review round 2 of the audit fixes** (15 December 2026; three outside reviews, 8,
8.5 and 9 out of 10; every change covered by a test that failed before it; no new saved
field, `LEVEL` stays 5):

- **A couple's earliest age: each person moves earlier until they reach now**
  (`retire::retire_ages`, `retire::answer`). "Ahead" are those whose typed age is above
  their age now. While anyone is ahead, at shift `s` each of them retires at `max(typed + s,
  age now)` and everyone else (at or past their typed age) retires now at every shift; the
  search runs from the shift that brings the *last* of those ahead to now (everyone retiring
  now) to the one that takes the first of them to `MAX_RETIRE_AGE`. With nobody ahead,
  everyone retires now, or all move later (round 3, below); the search always holds the plan
  as asked, so a plan that lasts as asked always has an answer (a partner aged 111 found
  none). 65 typed at 65 beside 65 typed at
  60 now answers 65 & 60 (it said 65 & 65); 60 and 62 both typed 65 answer 60 & 62 (it said
  62 & 62). Try stays stable: someone it brought to now is no longer ahead and is held
  there, and for those still ahead the new shifts are the old search's earlier ones
  (`every_couples_answer_lasts_…` checks it over many couples, with "everyone now when that
  lasts"). `plan` is unchanged: its years to retire is already the latest of those ages.
- **A book put back after a conflicting save** syncs its folder in both outcomes (put back,
  or the displaced file left and named): whichever names are left survive a power cut
  (`revision::publish`).
- **A headline that reads "$0"** takes the ordinary ink: Net worth's headline, household
  take-home and Cash flow's Spent (and Kept) ask `Money::is_negative_whole` /
  `Money::reads_zero_whole`, the one test of "zero in whole units" (`MoneyText::ink`,
  `ChangeText`, `owed_words_whole` and Expenses' small figures use it too). Scenes:
  `networth-headline-zero`, `pay-household-zero`, `cashflow-refund-zero`.
- **The payday column** gives a spare cent only to a row with an amount for the year: a row
  that is nothing for the year (a federal tax of zero beside a negative take-home) is nothing
  each payday (`payday::shares`; all rows only if none has an amount).
- **Today's money under A regular investment** names what goes in: "the starting amount
  counts at its value today" with no regular amount, "… and each deposit at its value when
  it goes in" with both, as the nominal note does.

**Decided in review round 3 of the audit fixes** (15 December 2026; three outside reviews, 8,
9 and 8.5 out of 10; no new saved field, `LEVEL` stays 5):

- **With nobody ahead, everyone moves later from their age now**, by the same number of
  years (`retire::retire_ages`, `least_past`): round 2 moved each from their typed age, so
  a typed age long passed held its person at "now" while the other moved. 67 and 69, both
  typed 65 and a year short, answer 68 & 70 (it said "at 68, with your partner retiring now
  (at 69)"); both 70, typed 60 and 68, five years short, answer 75 & 75 (it said 70 & 75).
  Someone already at `MAX_RETIRE_AGE` stays at now and bounds nothing (60 beside a partner
  of 111 found no age). The household's year is unchanged: at shift `s` the plan retires
  `s − least_past` years from now, which is what the ages now say. Try is stable as before
  (those it moved are ahead afterwards, and their earlier shifts are the ones that came
  short).
- **A change badge with no percentage** (last year's bills came to nothing) shows the
  amount, so it follows the amount's rule: one that reads "$0" is "No change" in the muted
  ink, with no arrow (`ChangeText`; Overview's spending and utilities tiles).
- **Retirement's gains note** says "No counted account holds money taxed on gains now." when
  the counted gains-taxed accounts come to nothing: true with no such account and with one
  at zero (it said no account "is taxed on gains").
- **Looked at and left** (reviewers' findings not taken, each for the reason given):
  a starting amount whose exact value is a half-cent tie can land a cent either way
  ($157 at 3.5% for a year: $162.49), as every projection can (f64, rounded once at the
  edge); A regular investment's end value stops at Money's largest amount while "paid in"
  doesn't, which a regular amount alone already reached before the starting amount; at the
  top of a u64 ids count down, so recent-entry suggestions there are in the other order;
  `payday::shares` takes a cent off the largest remainder when asked to take one off, which
  a payslip never asks; a goal already reached whose month is past 40 years says "above
  target".
