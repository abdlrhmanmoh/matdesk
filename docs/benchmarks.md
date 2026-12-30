# Phase 2 benchmark protocol

**Next task: 2D.1.** Capture a release baseline before optimizing. This document describes the method, not measured results. [Pixel regression checks](visual-regression.md) are a separate correctness gate.

## Run what exists today

From the repository root on a quiet machine:

```sh
git rev-parse HEAD
git status --short
rustc -Vv
cargo build --release --example bench
target/release/examples/bench > target/bench-baseline.txt
```

The [existing Rust example](../examples/bench.rs) discards one warm-up and reports the median and p95 of 20 trials. It checks empty-cache, unchanged and gain-edit evaluation at 1024×640, parse-and-commit cost for a leaf edit, staged 320×200 material evaluation with cached inputs and a 192-pixel inspection cube. Its cold case clears a session cache; it is **not** process startup. `cache_bytes` measures retained cache entries, not peak resident memory. See [historical microbenchmark notes](incremental.md#release-microbenchmark).

## Extend the harness next

The following matrix is proposed; the current example does **not** implement it. Start with the [compact wall](../examples/brick_wall/compact.matdesk) and [braided trim](../examples/curve_map.matdesk). Add [Phase 2 materials](material-library.md) as they ship.

1. Fix graph revision, parameters, seed, targets and cache budget. Include 384×256, 512², 1024² and 2048². Attempt 4096² only with adequate memory headroom; record skipped cases and reasons. Compare one worker, four workers and the machine default, noting the actual count.
2. Evaluate the six PBR targets together. Time document load, empty-cache evaluation, unchanged warm evaluation and edits separately. For the wall, compare `dirt` (appearance), `joint` (geometry) and `seed` changes. Restore the same starting state before each trial. Record cache hits, evaluated nodes and retained bytes. Verify which outputs stayed unchanged.
3. Measure fresh-process export separately, including PNG encoding and filesystem writes. Report peak resident memory using an OS process monitor and name the tool. Do not add per-stage medians together as an end-to-end result.
4. Discard one warm-up, collect 20 trials per case, report median and nearest-rank p95, and retain raw timings. Repeat the same matrix on the same host for comparisons. Check decoded outputs before interpreting performance differences.

## Results log

No Phase 2 measurements recorded yet. For each run provide date, revision and dirty state, CPU, RAM, OS, compiler, build flags, cache budget, graph parameters and timing boundaries. Link the raw data or reproducible command. Use one row per case:

| Graph and targets | Domain | Workers | Case | Trials | Median ms | p95 ms | Peak RSS MiB | Hits / evaluated | Cache MiB |
|---|---|---|---|---|---|---|---|---|---|

Use `n/a` for unavailable metrics, not zero. Record failures, memory limits and output differences alongside successful runs. Choose [2D.2](phase-2-backlog.md#2d--performance) only after identifying a repeatable bottleneck.
