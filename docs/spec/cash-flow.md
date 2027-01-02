# Cash flow

**Cash flow.** A screen of its own (sidebar, View › Cash Flow ⌘4; File › Add Income… ⌘I),
with five views in its fixed tab row under the toolbar: **By month**, **Income**,
**Schedules**, **Calendar**, and **Next 12 months**. By month and Income cover recorded receipts (date,
positive amount, source, note) against every logged bill once over Cash flow's own period
(B10's presets, never past today): By month gives income, spent, kept and the savings rate
(kept ÷ income, to a tenth of a percent) with loan-gap checks. The table heading gives the
dates covered by the totals, even when the months span several pages. Income lists the receipts
(with a lasting `From schedule` chip on automatically recorded ones, a source filter, two
recent entries to reuse, and a temporary `Just recorded` review batch; the list shows nine at
the default size, and as many as fit a taller window with the note under it). A month's bill
links open Expenses with the bill list in view. Choose dates previews how many entries and
bills the dates hold; an end date before the start shows Expenses' error notice instead, and an
unfinished date shows neither. **Schedules** manages recurring income rules (`Daily` through `Yearly`, `Twice a month`, and
month-end `Last day`, starting today or later, optionally filled from Pay in New or Edit
schedule) and lists upcoming occurrences with per-occurrence `Change`, `Skip once`,
`Restore` and `Undo`; a schedule filled from Pay remembers which person and Pay figure were
copied (`IncomeSchedule::pay_link`), showing a quiet notice on the row and in Edit schedule
whenever Pay's take-home or frequency differs, without ever updating the schedule
automatically. When an occurrence's date arrives while an open book is writable, it is
recorded idempotently as an ordinary receipt (holding collisions for review, and never
recreating a deleted receipt).
**Calendar** shows scheduled income and bills with a reminder together one month at a time,
starting on the current month with a month picker (the same toolbar context trigger as By month
and Income) plus previous/next month and `Today` controls. A summary strip totals scheduled
income and estimated bills separately—never mixing unrecorded and recorded amounts, keeping
already-recorded totals on a line beneath each when a current or future month has both, counting
reminders with no prior amount in words (`1 bill has no amount yet`), reporting totals that
exceed the currency range as `Too large to total`, and headlining `Recorded income` / `Recorded
bills` in wholly recorded or past months (with any remaining unrecorded or unlogged items on
the supporting line)—beside an `All` / `Income` / `Bills` filter.
A Sunday-first monthly grid sits beside a virtualized dated list (or above it on narrow
windows): selecting a date highlights its entries and scrolls them into view, choosing an entry
highlights its date, arrow keys move across days, months, and list rows with roving tab stops,
and opening an entry launches the existing receipt, schedule, payment-change, bill-log,
bill-edit or match-review dialog in place without losing the month, filter or selection (showing
any payment-change undo or reminder-status strip right on Calendar rather than leaking it to
another tab). Skipped, moved, recorded and matched occurrences come straight from the
existing schedule and reminder rules (a reminder paused with its subscription has no entry on the
dates inside the pause, nor on an earlier unanswered one while the pause lasts) so a recorded item replaces its estimate once (shown in
the grid as a quiet outlined pill with a check mark so part-recorded months read at a glance);
unlogged reminders on or before today stay on their date marked `Usually logged by now`
(matching Recurring bills and Overview); one-off receipts and bills
without a reminder are excluded and a note under the grid says so along with where bill
estimates come from. Viewing Calendar never writes, posts a bill, or records income, and never
shows or suggests a checking balance.
**Next 12 months** totals scheduled income across the next 12 full calendar months against
one session-only monthly spending figure (seeded from the last 12 full months that have
bills), shows monthly income/spending bars and drill-down into Schedules, and shows one
comparison line against Projections' Expected scenario without changing Projections. From a
month opened in Schedules, the blue ‹ Next 12 months link returns to that view. Nothing
is inferred from balances or projections, and Pay never updates any schedule or receipt
automatically. Checking and savings deposits confirmed during **CSV import** are recorded as
ordinary receipts when the import posts; deposits that match an existing receipt, a held
schedule match, or an upcoming scheduled payment can be matched during review so scheduled
income is counted once.
