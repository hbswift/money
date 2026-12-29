# Performance

Timings come from `--profile perf` (release codegen, no incremental), as Rune's own docs say.
`src/perf_tests.rs` builds ten years of a heavy user's data (20 accounts, 120 snapshots, 4,800
bills) and times one headless frame after each common input. The command is in [build](build.md).

The latest measurements, to compare a change with (23 December 2026, Rune `6e57ad774e94`, one
commit before the pin):

| Input | Median | Worst |
| --- | --- | --- |
| Switching screens | 7.7 ms | 21 ms |
| Switching Net worth's tabs | 3.4 ms | |
| A keystroke in Add bill | 3.5 ms | |
| A keystroke in a 40-year rate | 7.3 ms | |
| Cash flow's Income with 600 receipts | 12.8 ms | |

Rune's update of that day took switching screens from 5.4 to 7.7 ms; Money's own changes had kept
every figure within noise until then. Compare on a quiet host, a few runs of each side in turn.

Headless numbers leave out GPU upload and presentation. Nothing is cached: if a screen gets slow,
cache derived data with `rune::Selector` (Rune README, "Derived data and reactive regions") rather
than per frame.

## CSV import persistence (`perf_csv_import_draft_and_handled_rows`)

Measured on top of ten years of heavy data (20 accounts, 120 snapshots, 4,800 bills, 0.85 MB base)
with `--profile perf` (29 December 2026):

| Workload | Added size | Serialize (`to_bytes`) | Load (`folder::parse`) | Verified disk write | Recompute |
| --- | --- | --- | --- | --- | --- |
| 5,000-row open draft | +1.99 MB (2.84 MB total) | 5.54 ms (worst 6.99 ms) | 21.75 ms (worst 23.71 ms) | 59.84 ms (worst 70.14 ms) | 10.90 ms (worst 11.03 ms) |
| 20,000 handled rows (recompute 200-row import) | +4.64 MB (5.50 MB total) | 14.75 ms (worst 17.38 ms) | 30.39 ms (worst 30.85 ms) | 92.94 ms (worst 95.30 ms) | 3.12 ms (worst 5.27 ms) |

Disk writes run off the UI thread on the store's background thread; draft rows store each file's
parsed rows once with only ids and decisions, and handled rows are flat records indexed on demand.
