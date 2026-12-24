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
