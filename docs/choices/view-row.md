# One view row on every screen

**Decided: one fixed view row across screens** (December 2026; no saved fields changed,
`LEVEL` stays 5):

- Every screen with views (**Net worth**, **Expenses**, **Cash flow**, **Projections**) puts
  its view switch in `TopBar::fixed_row` via `ui::view_row` with `SegmentedControl::as_tabs`,
  so the tabs sit at the same `(x, y)` on every screen and detail page (sidebar shown or
  hidden). Screens without views (Overview, Pay, Retirement, Settings) and Net worth before
  the first snapshot show no row.
- Net worth moves **Accounts / Snapshots / Saved vs grew / Holdings** out of the section
  heading into the fixed row; section headings (`Accounts`, `Saved vs grew`, `Current
  holdings`) keep each view's own table controls (comparison date pickers, interval pickers
  and `Edit amounts`, `By holding / By kind` and `Add holding`). An account's page and a
  holding's page keep the row with the tab they were opened from selected; an account's back
  link names its return tab (`‹ Accounts` or `‹ Holdings`, and opening an account from a
  goal selects `Accounts`). Since January 2027 Snapshots has **Snapshots / Milestones** at the row's
  trailing edge ([milestones](milestones.md)).
- Cash flow moves **By month / Income** out of the toolbar into the fixed row.
- Projections (which has had **Life events** after Scenarios since January 2027, and says
  "Investment" in a narrow page, and **Saved forecasts** last) moves **Scenarios / Regular investment / Goals** out of the toolbar into the
  fixed row, with the shared horizon (`1Y`–`40Y`, `Custom`) at the row's trailing edge on
  Scenarios and Goals; the custom stepper wraps under the presets without shifting the tabs. Where the presets
  don't fit beside five tabs they are a list ("10 years"), with the same choices.
  A goal's page keeps the row with `Goals` selected.
