# Projections

**Projections.** Starting from the latest snapshot. Each account has assumptions: an annual rate
(growth for assets, interest for liabilities; may be negative) and a monthly amount (contribution
for assets, payment for liabilities). Monthly compounding; a liability stops at zero. **Scenarios**
are named sets of these assumptions (defaults: Conservative, Expected, Optimistic); the user can
add, rename, duplicate and delete them and edit any account's assumptions per scenario. Choose a
horizon (1–40 years): a chart draws every scenario's net worth as its own line, and a table gives
each scenario's projected net worth at milestone years, with assets and liabilities (**Projected
milestones**, in words of their own because Net worth's Milestones are dates gone by).
The scenario summary highlights the row whose assumptions are open for editing.
If a prerequisite is missing, one message in the page body offers the relevant next
step, Add account, Update balances or Add default scenarios. The view tabs stay available.

**Life events** (issue #22). Projections' second view (in Projections' fixed view row): what some
dated deposits and withdrawals do to a scenario. An event has a name, an account, a direction, an
amount, and is once in a month, monthly from a month, or monthly from a month through another. The
events are saved with the book, one list for every scenario, each with its own switch. Only this
page uses them, and it says so. It shows net worth at the horizon with the events that are on and the
difference from the scenario chosen; when it first reaches the amount Goals asks about, and how much
sooner or later than the scenario does; a chart of the difference, or of both lines, with each event
numbered at its first month; and the list: number, month, name, what it does in words, amount, switch.
Pressing an event edits it, and Delete in the form asks first. The horizon and Today's money are
shared with Scenarios and Goals. An event on a debt is an extra payment or more borrowed.
An event in the latest snapshot's month or before, past the horizon, or on an archived or deleted
account isn't counted, and its row says why. A withdrawal the account can't cover still counts in
full, and the page says which account runs short, when and by how much. With every event off, the
figures are the scenario's own. The choices are in [life events](../choices/life-events.md).

**A regular investment.** Projections' third view, in the same row, apart from the
scenarios so the same money isn't counted twice: a starting amount (optional, already
invested today, growing for the whole term; the owner's call, 14 December 2026), an amount,
how often (weekly, every two weeks, monthly, quarterly, yearly), at the beginning or end of
each period, an annual rate and a number of years give what it grows to, what was paid in and the growth, a chart of the
two, and a table of the years along the way with the rate two points either side. Compounding
is yearly by default with a visible Yearly/Monthly switch; the screen states which is in use
and gives the other answer. The inputs are saved with the book (`Data::invest`).

**Today's money** (B5). A switch under the Projections chart (and in the calculator and the
Goals question): every future amount shown in today's purchasing power, N ÷ (1 + p)^(t/12)
rounded to the cent (the chart, end labels, headline, milestones, year by year, each
account's future value, the first-crossing chip; the calculator counts each deposit at its
value when it goes in). Rates and payments stay as entered. The rate follows Retirement's
inflation (3% to start) unless the book sets its own in the Inflation popover (0–20%, two
decimals; Apply only). The switch is this Mac's, per book; it starts off.

**Goals** (B6). Projections' fourth view. Above: when each scenario's net worth first
reaches an amount (a million to start; the milestone chip brings its own), its value at the
horizon and over or short, in the units the switch says. Below: named goals, each a fixed
target on one or more asset accounts with an optional month: progress (the latest balances'
total, never inflated), the target, and under the chosen scenario the first month it is
reached and how it stands at the target month (short, ahead, on target). When balances are unavailable,
the target stays under Target and the projected date is blank. In compact windows the
target appears under Progress and the date gives way to the update prompt. A goal opens its
own page (the accounts that count, every scenario's estimate). Goals are never added
together and set nothing aside. Add goal / Edit goal (a name, a target, a month, the
accounts); Delete asks first.

**Saved forecasts** (issue #42). Projections' fifth view: a scenario's projection kept as it was, beside
the balances recorded since. **Save forecast** asks for an optional name, a scenario and how far ahead.
What it keeps never changes, whatever is later done to the scenario, its accounts, the snapshots or
the inflation rate; it can be renamed, and Remove asks first. Life events aren't part of it, and the
form says so when any are on. The view shows how far net worth is ahead of or behind the forecast on
a date, in money and as a percentage, with both figures; a chart of the two lines or of the
difference, from the forecast's start through the last snapshot it covers; and **What made the
difference**: each account group's forecast, recorded balance and effect on net worth, opening to its
accounts, and the same in a sentence. It starts on the latest snapshot within the forecast; any other
is a press on the chart or a choice from the list of dates. An account that is only in the
forecast or only in the snapshot can't be compared: it counts as it does on Net worth and is named, with
why, and a line under the headline says how far the others are from the forecast. Notes say when the starting snapshot was changed or is no longer there, when
two months or more went by with nothing recorded, and when later snapshots fall after the forecast's
end. **Saved assumptions** opens a page of what was assumed for each account, to read. With Today's
money on, every amount is in the latest snapshot's money at the inflation rate saved with the
forecast. Before there is anything to compare, the view says what it is waiting for. The choices are
in [saved forecasts](../choices/saved-forecasts.md).
