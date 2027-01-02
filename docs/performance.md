# Performance

Timings come from `--profile perf` (release codegen, no incremental), as Rune's own docs say.
`src/perf_tests.rs` builds ten years of a heavy user's data (20 accounts, 120 snapshots, 4,800
bills) and times one headless frame after each common input. The command is in [build](build.md).

The latest measurements, to compare a change with (30 December 2026, averages of two runs of each
side in turn on a quiet host). The old column is the same code on Rune `60692252b953`:

| Input | Rune `1e8b886a0770`: median | Worst | Old median |
| --- | --- | --- | --- |
| Switching screens | 5.0 ms | 12.3 ms | 7.3 ms |
| Switching Net worth's tabs | 3.7 ms | 7.1 ms | 3.6 ms |
| A keystroke in Add bill (4,800 / 19,200 bills) | 3.1 / 3.3 ms | 3.6 ms | 3.0 / 3.2 ms |
| Hovering Projections' 40-year chart | 5.6 ms | 6.7 ms | 5.5 ms |
| A keystroke in a 40-year rate | 6.9 ms | 7.9 ms | 6.8 ms |
| Export CSV toggle notes (4,800 / 19,200 bills) | 4.9 / 5.1 ms | 6.9 ms | 3.3 / 3.5 ms |
| Cash flow's Income with 600 receipts | 9.5 ms | 10.6 ms | 11.5 ms |

Export CSV's toggle is the one that got slower. The extra 1.6 ms or so is all in the one frame that adds or
takes away the preview's Note column; the press and the frames after it cost what they did. It is
Rune's own work, whatever the number of bills, and is left alone.

Compare on a quiet host, a few runs of each side in turn.

Headless numbers leave out GPU upload and presentation. Hot screens cache derived data with
`rune::Selector` (Rune README, "Derived data and reactive regions") and static chart geometry/labels
so repeated frames avoid rescanning records or rebuilding unchanged plot paths.

## Saved forecasts (`perf_saved_forecasts_beside_three_thousand_snapshots`)

Eight years of daily snapshots (3,000) in 40 accounts, and 30 forecasts of 40 years (2 January 2027,
`--profile perf`). The chart's points, the list of dates and the comparison shown are kept between
frames; what is left is mostly the chart's 3,000 places to point at.

| Input | Median |
| --- | --- |
| Opening the view the first time | 54 ms |
| Coming back to it | 18 ms |
| Switching forecast | 40 ms |
| Switching Net worth / Difference | 18 ms |
| Hovering the chart (Net worth's history chart on the same book: 20 ms) | 11 ms |
| Opening or closing the list of dates, which draws every date | 174 ms |

## Milestones (`perf_two_hundred_milestones_beside_three_thousand_snapshots`)

The same 3,000 snapshots, without milestones and with 200 (2 January 2027, `--profile perf`). The chart's
3,000 places are most of each figure; finding a row's nearest snapshot is a binary search.

| Input | None | 200 |
| --- | --- | --- |
| Switching Snapshots / Milestones | 25 ms | 38 ms |
| Hovering the chart over Snapshots | 18 ms | 23 ms |
| Hovering the chart over the list of milestones | 16 ms | 25 ms |
| Pressing a number on the chart | | 28 ms |

## Monthly review (`perf_monthly_review_with_ten_thousand_bills_and_three_thousand_snapshots`)

10,000 bills beside the same 3,000 daily snapshots of 40 accounts (2 January 2027, `--profile perf`). A
month is worked out once and kept until the book changes, so typing in the note doesn't work it out again.

| Input | Median |
| --- | --- |
| Working a month out (the mean of 40) | 0.5 ms |
| Overview, then the page (two frames, mostly Overview's) | 35 ms |
| Another month | 2.0 ms |
| Opening or closing the list of 100 months | 3.6 ms |
| A keystroke in the note | 1.0 ms |

## CSV import persistence (`perf_csv_import_draft_and_handled_rows`)

Measured on top of ten years of heavy data (20 accounts, 120 snapshots, 4,800 bills, 0.85 MB base)
with `--profile perf` (30 December 2026):

| Workload | Added size | Serialize (`to_bytes`) | Load (`folder::parse`) | Verified disk write | Recompute |
| --- | --- | --- | --- | --- | --- |
| 5,000-row open draft | +1.99 MB (2.84 MB total) | 5.49 ms (worst 6.13 ms) | 16.22 ms (worst 16.87 ms) | 28.22 ms (worst 41.01 ms) | 2.30 ms (worst 2.60 ms) |
| 20,000 handled rows (recompute 200-row import) | +4.64 MB (5.50 MB total) | 14.39 ms (worst 16.36 ms) | 21.98 ms (worst 22.80 ms) | 52.21 ms (worst 63.01 ms) | 1.01 ms (worst 1.08 ms) |

Disk writes run off the UI thread on the store's background thread; draft rows store each file's
parsed rows once with only ids and decisions, and handled rows are flat records indexed on demand.
