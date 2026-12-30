# Cash flow

**Cash flow.** A screen of its own (sidebar, View › Cash Flow ⌘4; File › Add Income… ⌘I),
with four views in its fixed tab row under the toolbar: **By month**, **Income**,
**Schedules**, and **Next 12 months**. By month and Income cover recorded receipts (date,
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
