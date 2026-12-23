# Net worth's Overview tab

**Decided while building Net worth › Overview** (21 December 2026; raises `LEVEL` from 7 to
8, `VERSION` stays 2):

- **Fixed view row and summary continuity:** `Overview` is segment 0 of Net worth's fixed
  view row (`Overview / Accounts / Snapshots / Saved vs grew / Holdings`) with accessible
  description `"Net worth overview"`; the existing summary block and history chart remain
  above all five tabs (beside their contents in a large window, `Layout::wide`). When viewing the latest snapshot on Overview, the headline
  `Total net worth on {date}` is a clickable drill-down into Total net worth.
- **Wire invariants with `serde_ignored` preserved:** `Account` deserializes through a
  private `RawAccount` struct so `books::folder` still catches unfamiliar fields via
  `serde_ignored` while rejecting invalid `Account::breakdown` invariants (asset fields on a
  liability, `share_bps` outside `1..=9999`, or `second_class == primary`) as `Damaged` at
  `<= LEVEL` and `Newer` at `> LEVEL`.
- **Single-modal child flow:** opening `Net worth choices` from Add account or Edit account
  unmounts the parent dialog while preserving its draft, applies changes on `Apply`, and
  restores the parent on close so only one modal is active at a time.
