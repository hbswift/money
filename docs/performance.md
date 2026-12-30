# Performance

Timings come from `--profile perf` (release codegen, no incremental), as Rune's own docs say.
`src/perf_tests.rs` builds ten years of a heavy user's data (20 accounts, 120 snapshots, 4,800
bills) and times one headless frame after each common input. The command is in [build](build.md).

The latest measurements, to compare a change with (30 December 2026, Rune `60692252b953`,
averages of two runs on a quiet host):

| Input | Median | Worst |
| --- | --- | --- |
| Switching screens | 7.3 ms | 14.9 ms |
| Switching Net worth's tabs | 3.5 ms | 7.2 ms |
| A keystroke in Add bill (4,800 / 19,200 bills) | 3.0 / 3.2 ms | 3.9 ms |
| Hovering Projections' 40-year chart | 5.4 ms | 6.6 ms |
| A keystroke in a 40-year rate | 6.9 ms | 8.8 ms |
| Export CSV toggle notes (4,800 / 19,200 bills) | 3.4 / 3.6 ms | 4.6 ms |
| Cash flow's Income with 600 receipts | 11.3 ms | 12.5 ms |

Compare on a quiet host, a few runs of each side in turn.

Headless numbers leave out GPU upload and presentation. Hot screens cache derived data with
`rune::Selector` (Rune README, "Derived data and reactive regions") and static chart geometry/labels
so repeated frames avoid rescanning records or rebuilding unchanged plot paths.

## CSV import persistence (`perf_csv_import_draft_and_handled_rows`)

Measured on top of ten years of heavy data (20 accounts, 120 snapshots, 4,800 bills, 0.85 MB base)
with `--profile perf` (30 December 2026):

| Workload | Added size | Serialize (`to_bytes`) | Load (`folder::parse`) | Verified disk write | Recompute |
| --- | --- | --- | --- | --- | --- |
| 5,000-row open draft | +1.99 MB (2.84 MB total) | 5.49 ms (worst 6.13 ms) | 16.22 ms (worst 16.87 ms) | 28.22 ms (worst 41.01 ms) | 2.30 ms (worst 2.60 ms) |
| 20,000 handled rows (recompute 200-row import) | +4.64 MB (5.50 MB total) | 14.39 ms (worst 16.36 ms) | 21.98 ms (worst 22.80 ms) | 52.21 ms (worst 63.01 ms) | 1.01 ms (worst 1.08 ms) |

Disk writes run off the UI thread on the store's background thread; draft rows store each file's
parsed rows once with only ids and decisions, and handled rows are flat records indexed on demand.
