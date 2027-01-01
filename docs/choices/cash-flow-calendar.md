# Cash flow's Calendar

**Decided while building Cash flow › Calendar (issue #23)** (31 December 2026; no book format
change, `model::LEVEL` stays 2):

- **Session-only view state, strictly read-only when browsing:** the viewed month, `All` /
  `Income` / `Bills` filter, and selected date or entry stay in `CalendarUi` and are never
  saved in the book. Looking at any month never writes to disk, posts a bill, or triggers
  automatic schedule recording, and never shows or suggests a live checking balance.
- **What appears and what is left out:** only recurring income schedules (plus receipts
  carrying `scheduled_origin` and held `pending_matches`) and recurring bill reminders (plus
  bills referenced by `Reminder::resolved`, `earlier`, or `seed`) appear. One-off receipts and
  bills without a reminder are omitted, and the footnote under the grid says so alongside
  where bill estimates come from. A recorded receipt or bill replaces its scheduled or
  reminder estimate so it appears once.
- **Totals never silently mix unrecorded and recorded amounts:** in current and future months
  with items still to come, the headline totals show `Scheduled income` and `Estimated bills`
  only, placing any already-recorded sum on a supporting line beneath (`$X already recorded`).
  Wholly recorded months and past months headline `Recorded income` and `Recorded bills`,
  listing any remaining unrecorded or unlogged amount on the supporting line without mixing it
  into the recorded total. Totals that overflow `±MAX_CENTS` display `Too large to total`
  instead of clamping. Reminders with no prior logged bill carry `amount: None`, stay out of
  `Estimated bills`, and are counted in words (`1 bill has no amount yet`).
- **Grid distinction and due-today reminders:** recorded items in grid cells use a quiet
  outlined pill with a leading check mark (while upcoming/estimated items use filled tinted
  pills without a check mark) so part-recorded months can be read from the grid in both themes
  and without colour alone. Unlogged reminders on or before `today` stay on their date marked
  `Usually logged by now` in calm muted/bill styling—not amber—matching `Reminder::pending`,
  Recurring bills, and Overview.
- **Two cases with no stored link in today's book format:** Calendar does not guess at either:
  1. A manually typed receipt kept in place of a scheduled payment via `KeepOne` (advances
     `processed_through` / `consumed_early` without setting `scheduled_origin`).
  2. Historical bills dated before a reminder's `anchor` that are not referenced by
     `Reminder::resolved`, `earlier`, or `seed`.
- **Toolbar context in read-only newer books:** the month picker reuses
  `expenses::period::trigger` beside the toolbar divider with previous/next month and `Today`
  controls inside `ui::edits::looking()`, so browsing and filtering stay usable in read-only
  newer-format books while all editing actions stay hidden.
