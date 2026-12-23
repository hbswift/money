# Performance

How timings are taken, and every measurement so far.

- **Performance numbers** come from `--profile perf` (release codegen, no incremental), as
  Rune's own docs say. `src/perf_tests.rs` builds ten years of a heavy user's data (20
  accounts, 120 snapshots, 4,800 bills) and times one headless frame after each common input.
  Measured after the Open Book redesign: every interaction 1.7–4.7 ms median (a keystroke in
  Add bill 2.3 ms; 3.6 ms with 19,200 bills; changing the Expenses year 4 ms; switching screens
  4.7 ms median, 15 ms worst). Measured again after item 14's phase 3 (2026-12-13, the
  same data): 2.2–6.6 ms median (a keystroke in Add bill 3.4 ms; 4.6 ms with 19,200 bills;
  changing the Expenses year 5.2 ms; a keystroke in a 40-year rate 6.6 ms; switching screens
  5.4 ms median, 19 ms worst). After review round 1 (2026-12-13): the same, within noise
  (switching screens 5.4 ms median, 18 ms worst; a keystroke in a 40-year rate 6.9 ms), and Cash
  flow's Income with 600 receipts 12.9 ms a frame, a keystroke in Add income over it 2.0 ms.
  After review round 2 (2026-12-13): within noise (switching screens 5.3 ms median, 18 ms
  worst; a keystroke in a 40-year rate 6.6 ms; Cash flow's Income 13.1 ms, a keystroke in Add
  income over it 2.9 ms). After review round 3 (2026-12-13): within noise (switching screens
  5.1 ms median, 17 ms worst; a keystroke in a 40-year rate 6.8 ms; Cash flow's Income 13.0
  ms, a keystroke in Add income over it 2.7 ms). After grouping as typed and instant
  switching (2026-12-14): a keystroke in Add bill 3.8 ms (4.5 ms with 19,200 bills), in
  Update balances 3.7 ms, in a 40-year rate 7.6 ms; switching screens 5.7 ms median, 19 ms
  worst; Cash flow's Income 15.1 ms, a keystroke in Add income over it 3.1 ms (a little above
  round 3's, one run on a busy host). After drawn grouping and every switch
  landing itself (2026-12-14): a keystroke in Add bill 3.5 ms (4.8 ms with 19,200 bills), in
  Update balances 3.4 ms, in a 40-year rate 6.6 ms; switching screens 5.4 ms median, 18 ms
  worst; Cash flow's Income 12.5 ms, a keystroke in Add income over it 2.6 ms. After recurring
  income schedules and Next 12 months (2026-12-21, ten years of data plus daily, biweekly and
  monthly schedules): Cash flow's Income 12.7 ms median (keystroke in Add income 2.0 ms),
  switching Schedules / Next 12 months 3.0 ms median (7.3 ms worst), keystroke in Monthly
  spending over 4,800 bills 2.1 ms median (3.3 ms worst). After Net worth › Overview
  (2026-12-21, ten years of data): switching screens 5.4 ms median (18.5 ms worst), Net
  worth: switch Overview / Accounts / Snapshots 3.1 ms median (9.9 ms worst), drill
  Liquid / Review / Overview 2.3 ms median (4.5 ms worst), Update balances keystroke 2.9 ms
  median (3.5 ms worst), hover history chart 2.2 ms median (2.5 ms worst).
  After the large-window layouts, Escape and Go to (2026-12-21): within noise (switching
  screens 5.4 ms median, 17 ms worst; a keystroke in Add bill 3.5 ms, in Update balances 2.9
  ms, in a 40-year rate 6.9 ms; Cash flow's Income 12.7 ms).
  After Rune `6e57ad774e94`, one commit before the pin (2026-12-23, six runs of each pin in turn): switching screens 7.7 ms
  median, 21 ms worst (5.4 and 18 on the old pin the same day; it is Rune's, not Money's); a
  keystroke in a 40-year rate 7.3 ms (6.5); switching Net worth's tabs 3.4 ms (3.0); the rest
  within noise (a keystroke in Add bill 3.5 ms; Cash flow's Income 12.8 ms).
  Headless numbers leave out GPU upload and presentation. Nothing is
  cached; if a screen gets slow, cache derived data with `rune::Selector` (Rune README,
  "Derived data and reactive regions") rather than per frame.
