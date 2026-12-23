# Income schedules and Next 12 months

**Decided while building recurring income schedules and Next 12 months** (21 December 2026;
raises `LEVEL` from 5 to 6, `VERSION` stays 2):

- **Fixed view row over toolbar switch:** following PR #14, Cash flow puts `By month`,
  `Income`, `Schedules`, and `Next 12 months` in `TopBar::fixed_row` (`ui::view_row`) rather
  than in the toolbar as drawn in the earlier mockups; the period picker stays in the
  toolbar context on By month and Income and is hidden on Schedules, Next 12 months, and
  during `Just recorded` batch review.
- **No silent cap in `All dates`:** Upcoming payments loads 12 months at a time and offers a
  `Show more` button in the footer whenever any matching schedule has occurrences beyond the
  loaded range, so distant schedules (or multi-year scrolling) are always reachable without
  building unbounded lists.
- **Idempotency watermark + early-consumption list:** each schedule persists
  `processed_through` (monotonic high-water mark for nominal slots), `consumed_early` (for
  occurrences moved earlier than their nominal date so they never double-record when the
  nominal date passes), and `pending_matches` (collisions held on return until resolved),
  while `Data::record_ids()` also retains schedule ids referenced by surviving receipts'
  `scheduled_origin` so deleting a schedule can never cause id reuse even at `u64::MAX`.
- **Read-only newer book guard:** `books::guard::banner` appends the overdue unrecorded
  payment count (`Data::overdue_schedule_count`) when a read-only newer book has due
  schedules, while `Next 12 months`'s session-only Monthly spending field and `Schedules`'s
  filters stay usable under `ui::edits::looking()`.
