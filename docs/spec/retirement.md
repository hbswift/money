# Retirement

**Retirement.** A screen of its own (sidebar, View › Retirement ⌘7): from your age, the age
you would like to retire at and what you expect to spend each month, whether the money lasts
and the earliest age at which it would. It starts from this book's accounts (the latest
balances, with a tick-list of what counts: not the house or the car by default, never a
debt). Taxes are a rate per kind of money, typed with federal and state combined: taxed as
income (401(k), IRA), taxed on gains (brokerage), not taxed (Roth, HSA, cash); each account's
kind is asked for on this page, starting from a guess (`Account::tax`). Spending is in
today's money and rises with inflation (3% to start); results are in today's money. The test
is year by year until an end age (95 to start); growth and contributions before retirement
come from a Projections scenario (Expected to start), with one rate after; other income
(Social Security, a pension) is lines from an age, taxed or not; money is spent in a fixed
order (gains-taxed, income-taxed, untaxed); one or two people. **Money taxed on gains is
taxed on its gain only** (the owner's call, 14 December 2026, reversing the gains rate on the
whole withdrawal): it carries a cost basis, the costs of the counted accounts' holdings that
have one (each no higher than its value) plus every contribution before retirement; a
holding with no cost and the part of a balance not in holdings count as all gain. A
withdrawal is taxed on the share `1 − basis ÷ value` and takes that much of the basis with
it; the page says how much of the starting balance has a known cost. The 4% rule's figure sits
beside the answer as a cross-check. The page lists its assumptions and says it is an
estimate, not financial or tax advice. Inputs are saved in the book (`Data::retire`).
