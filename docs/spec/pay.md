# Pay

**Pay.** A screen of its own (sidebar, View › Pay ⌘6), feeding nothing else **except**
draft fills and schedule-change notices in Cash flow: Add income offers a button per person
to fill a receipt draft (saved receipts keep no link to Pay), and Pay's `Schedule in Cash
flow` link plus Schedules' `Start from Pay` / `Fill from Pay` buttons (in both New and Edit
schedule) copy a person's take-home per payday, name and frequency into a schedule draft (no
bonuses, no what-if), editable and never saved by itself (refilling an existing schedule of
the same frequency kind preserves its `Last day` / custom `Twice a month` day choices; a
changed frequency kind follows the normal edit rules). A schedule saved from a draft
filled from Pay remembers that person and the Pay figure copied (`IncomeSchedule::pay_link`)
so Cash flow can quietly notice when Pay changes and offer to open Edit schedule ready to
fill; changing Pay never updates a schedule or receipt automatically, and deleting a person
clears the link cleanly. One or more
people, each with a salary, how often they are paid (weekly, every two weeks, twice a month,
monthly), and the taxes and deductions of their payslip as their own lines: a percentage or
an amount per payday, coming off before tax (lowers taxable pay), as a tax (on taxable pay)
or after tax. The payslip uses blue names for editable lines. Calculated income tax
uses ordinary text with the table year and filing details.

**Income tax can be worked out instead of typed**, opt-in per person: the
person form has an optional filing status (single, married filing jointly, married filing
separately, head of household) and an optional state, both chosen from lists. With a filing
status the payslip gains "Federal income tax" (taxable pay less the standard deduction for
the status and year, through that year's brackets); with a state as well, that state's
income tax from its table (its standard deduction and personal exemption off the taxable
amount where they are deductions, off the tax where they are credits); neither is ever
below zero, and a state with no tax on wages gets a note, not a line. **Two people who both
file married jointly are one return** (the owner's call, 14 December 2026, reversing "each
person on their own pay" for this case): when exactly two people in the book have that
status, federal income tax is worked out once on their combined taxable pay (one joint
standard deduction, the joint brackets) and shared between them in proportion to each one's
taxable pay, to the cent, the shares adding up exactly to the joint tax; their state income
tax the same way when both name the same state. When their states differ each state tax is
on its own pay; with one person filing jointly, or more than two, everyone is worked out on
their own pay, the way an employer withholds (said plainly, because it understates a
two-earner couple's tax). The what-if salary, the coming years (each year's tables, each
person's own raises) and the household total follow the joint figure; bonuses keep their own
withholding. The payslip says a joint row is the couple's tax and this person's share of it.
The payslip's Each payday column adds up to the take-home it shows, and every place that
states take-home per payday states that figure (`model::payday`). The worked-out lines are named with
the table year they come from, can't be edited or removed as lines (they go when the status
or state is cleared) and don't change what a typed percentage is of. Nobody's typed lines
are altered, so a federal or state income tax line typed by hand still counts: the form
and the page say to remove it, or that tax is taken off twice (an income tax line only: a
state's other typed taxes, such as disability insurance, stay). Social
Security, Medicare and everything else stay typed: the tables hold none of that. The
standard deduction and whatever deduction, personal exemption or credit a state's own table
gives (some give none), nothing else: no itemizing, no other credits, no dependents, no local taxes, none of the phase-outs or
recapture some states apply at higher incomes (the closing statement says so, and speaks of
state tax only when a state's table is in use; a state with no tax on wages is never said
to have an income tax, with or without a filing status). With
neither set the page is as it was. The page shows take-home a year and each payday, the
lines as a payslip from gross to take-home, "what if my salary were" (percentages scale,
fixed amounts stay, worked-out tax follows the brackets), bonuses (an amount or a percentage
of salary, every year or once, with their own withholding, never put through the brackets),
the coming five years under a yearly raise (a year can have its own; each year's tax from
that year's tables, or the latest there are, and the page says which year's stood in), and
past salaries with the date each took effect. Several people get a household total. It says
it is an estimate, not tax advice, and what the tables do and don't work out. Nothing of Pay
is on the Overview.
