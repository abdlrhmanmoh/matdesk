# Phase 2 benchmark protocol

**2D.1.** Capture a release baseline before optimizing. Use identical inputs, worker limits and trial counts for before/after comparisons. [Pixel regression checks](visual-regression.md) are a separate correctness gate.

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

## Run the material matrix

The [Rust harness](../examples/material_bench.rs) measures in-process evaluation. The [Linux driver](../scripts/benchmark.py) also times fresh CLI processes, compares decoded PNGs and collects process peak RSS via `wait4`. Requires Python 3 and Pillow. Run from the repository root with a new output directory (raw files are never overwritten):

```sh
cargo build --release --example material_bench --bin matdesk
mkdir target/phase2
python scripts/benchmark.py target/phase2/workers-raw.csv --domains 384x256 512x512 --workers 1 4 default --edits > target/phase2/workers.csv
python scripts/benchmark.py target/phase2/scale-raw.csv --domains 1024x1024 2048x2048 > target/phase2/scale.csv
# Released recipe worker sweep:
python scripts/benchmark.py target/phase2/recipes-raw.csv --graphs oak marble concrete --domains 384x256 512x512 --workers 1 4 default > target/phase2/recipes.csv
# Optional high-memory stress check, NOT a timing distribution:
python scripts/benchmark.py target/phase2/stress-raw.csv --domains 4096x4096 --trials 1 > target/phase2/stress.csv
```

The first command sequence compares worker limits and edits at preview sizes. The second scales the default configuration. Pass `--graphs wall` or `--graphs trim` to isolate the [compact wall](../examples/brick_wall/compact.matdesk) or [braided trim](../examples/curve_map.matdesk). The default graph selection remains wall and trim so the original baseline command stays comparable. Avoid concurrent renders. The memory-intensive verification pass compares cold and warm float bits and reports changed maps on stderr; it runs in its own process, outside timing and RSS measurements.

Each timed session starts empty, loads defaults and evaluates all targets twice. Each edit case repeats that setup in a new session before timing `load_with_parameters` plus evaluation. No previous edit can prime the cache. The `threads` column gives the resolved worker **limit**, not a guarantee of occupancy. `hits` and `evaluated` count visited names, not distinct kernels. Peak RSS is a process high-water mark, shared by load/cold/warm rows; an edit's peak includes setup. For export it is the maximum across measured child processes. Values include runtime overhead and may reflect the launcher's RSS floor for small jobs. Export writes to a temporary directory without forcing a disk flush. Raw rows retain nanoseconds and KiB, summaries use milliseconds and MiB.

## Measurement rules

1. Fix graph revision, parameters, seed, targets and cache budget. Include 384×256, 512², 1024² and 2048². Attempt 4096² only with adequate memory headroom; record skipped cases and reasons. Compare one worker, four workers and the machine default, noting the actual count.
2. Evaluate the six PBR targets together. Time document load, empty-cache evaluation, unchanged warm evaluation and edits separately. For the wall, compare `dirt` (appearance), `joint` (geometry) and `seed` changes. Restore the same starting state before each trial. Record cache hits, evaluated nodes and retained bytes. Verify which outputs stayed unchanged.
3. Measure fresh-process export separately, including PNG encoding and filesystem writes. Report peak resident memory using an OS process monitor and name the tool. Do not add per-stage medians together as an end-to-end result.
4. Discard one warm-up, collect 20 trials per case, report median and nearest-rank p95, and retain raw timings. Repeat the same matrix on the same host for comparisons. Check decoded outputs before interpreting performance differences.

## Results log

### 2D.1 · Wall and trim baseline

Measured 2026-12-30 (UTC host clock), engine and recipes at `a5671de` with the then-uncommitted harness published as `d1c4794`. Linux 7.4 x86-64, Ryzen 9 5950X (16 cores / 32 hardware threads), 62 GiB available system RAM, rustc 1.100.1, standard release profile, 512 MiB per session cache. Default limit: 8 workers. Graph defaults, six PBR targets, driver commands above. The [raw trial rows](measurements/materials-raw.csv) and [full summaries](measurements/materials.csv) include the 384×256 and 512² worker sweeps. The existing [microbenchmark run](measurements/microbenchmark.txt) is a different workload.

Selected default-worker results, median / p95 in milliseconds (20 trials):

| Graph | Size | Cold | Warm | Fresh export | Session peak MiB | Export peak MiB |
|---|---|---:|---:|---:|---:|---:|
| Wall | 512² | 115.39 / 116.92 | .097 / .102 | 153.87 / 155.02 | 145.5 | 148.0 |
| Trim | 512² | 105.88 / 108.80 | .019 / .021 | 144.35 / 146.96 | 39.6 | 41.2 |
| Wall | 2048² | 1204.62 / 1232.95 | .088 / .099 | 1684.48 / 1719.83 | 755.6 | 676.2 |
| Trim | 2048² | 1109.99 / 1122.53 | .025 / .026 | 1560.70 / 1577.60 | 563.8 | 548.3 |

At 512², one to eight workers reduced median cold time from 218.02 to 115.39 ms for the wall but only 133.32 to 105.88 ms for trim. Profile the trim path stages before assuming that adding workers helps. At 2048², both warm requests resolved all six targets without evaluating nodes. This does not imply that the entire intermediate graph fits in cache.

Wall edits at 512² with eight workers, including reload:

| Override | Median / p95 ms | Hits / evaluated | Outputs changed in verification |
|---|---:|---:|---|
| `dirt=0` | 3.49 / 3.65 | 11 / 5 | base color, roughness |
| `joint=.14` | 25.91 / 27.43 | 29 / 41 | all except metallic |
| `seed=419` | 73.60 / 77.57 | 57 / 111 | all except metallic |

The 4096² stress check exposed a cache limit. The five non-uniform targets alone need 576 MiB (two RGB and three gray f32 fields), more than the 512 MiB default. The unchanged wall request evaluated 186 names and trim evaluated 23. A larger configured budget is worth measuring before changing eviction policy. The CSV's single-sample rows are observations only; their median and p95 columns have no statistical meaning.

Worker comparisons and edit timings were limited to preview sizes to keep the run bounded. The larger domains use the default limit and unedited recipes. These local results are comparison points, not speed targets.

### 2E.1 · Oak, marble and concrete preview matrix

Measured 2026-12-30 (UTC host clock) on the 2D.1 host, engine at `c1c7ccb`, with the released recipes and harness. Standard release profile, six PBR targets, 512 MiB session cache, default limit 8 workers, 20 trials. The [raw trial rows](measurements/recipes-raw.csv) and [summaries](measurements/recipes.csv) cover 384×256 and 512² with 1, 4 and 8 workers. The larger 1024² and 2048² recipe domains remain for the profiling step; no 4096² recipe stress run was attempted.

Selected 512² results with eight workers, median / p95 in milliseconds:

| Material | Cold | Warm | Fresh export | Session peak MiB | Export peak MiB |
|---|---:|---:|---:|---:|---:|
| Oak | 141.96 / 143.57 | .144 / .150 | 181.63 / 187.13 | 212.7 | 214.2 |
| Marble | 119.70 / 122.47 | .103 / .108 | 158.35 / 160.18 | 146.6 | 148.5 |
| Concrete | 129.48 / 133.13 | .089 / .098 | 167.58 / 171.09 | 140.7 | 142.5 |

Reducing the worker limit from eight to one raised 512² median cold time from 141.96 to 245.52 ms for oak, 119.70 to 276.33 ms for marble, and 129.48 to 347.92 ms for concrete. Every warm request resolved all six targets with 6 hits and 0 evaluated nodes. At 384×256 with eight workers, median cold times were 54.87, 46.27 and 46.39 ms for oak, marble and concrete. Oak retains the largest cache footprint because its board layout, fibers and masks produce more field values.

The recipe exports matched decoded PNGs across worker limits. The [recipe tests](../tests/recipes.rs) separately verify worker independence and that a color-only control (`stain`, `pigment`, `dust`) reuses unaffected relief.

### 2D.2 · Parallel pointwise arithmetic

Measured 2026-12-30 (UTC host clock) on an Intel Core i5-11400H (6 cores / 12 threads), 15 GiB system RAM, rustc 1.100.0, standard release profile, 512 MiB session cache, default limit 8 workers. Baseline engine at `f08fc03`; both sides of each comparison ran back-to-back on the same host with the [harness](../examples/material_bench.rs) and [driver](../scripts/benchmark.py). Raw trials and summaries: [before](measurements/pointwise-before-raw.csv), [after](measurements/pointwise-after-raw.csv), and worker sweeps at 512²/1024² [before](measurements/pointwise-workers-before-raw.csv), [after](measurements/pointwise-workers-after-raw.csv).

Per-node timing at 1024² and 2048² showed the largest remaining serial share was full-plane pointwise arithmetic: each add, multiply, smoothstep or palette pass ran on the calling thread while expensive kernels already used workers. `field::pointwise` now uses the same scoped row workers for planes of 512² texels or more when more than one worker is configured; smaller planes and one-worker runs keep the original serial block loop. The larger generated code also slowed one-worker gradient noise; `gradient::layer` is now inlined, keeping one-worker pixels identical and cold medians within 5% of baseline.

Default-worker median / p95 in milliseconds, 20 trials (before → after):

| Material | Size | Cold | Fresh export | Session peak MiB |
|---|---|---:|---:|---:|
| Oak | 384×256 | 66.26 / 67.56 → 65.65 / 67.79 | 82.33 / 84.03 → 82.49 / 84.41 | 83.0 → 82.8 |
| Oak | 512² | 167.57 / 170.90 → 128.99 / 131.94 | 203.01 / 206.02 → 178.73 / 184.01 | 212.6 → 213.0 |
| Oak | 1024² | 569.48 / 577.64 → 320.74 / 354.54 | 730.89 / 748.30 → 555.78 / 578.83 | 548.4 → 549.0 |
| Oak | 2048² | 1891.45 / 1929.51 → 1167.75 / 1200.10 | 2476.59 / 2518.79 → 1727.58 / 1802.56 | 756.4 → 756.5 |
| Marble | 384×256 | 56.67 / 57.68 → 53.29 / 54.50 | 73.07 / 74.93 → 70.57 / 71.70 | 58.2 → 58.3 |
| Marble | 512² | 142.99 / 146.22 → 114.07 / 119.04 | 181.66 / 182.84 → 159.96 / 170.93 | 147.3 → 147.5 |
| Marble | 1024² | 527.22 / 538.73 → 365.38 / 381.16 | 644.81 / 657.73 → 528.09 / 535.61 | 532.2 → 532.3 |
| Marble | 2048² | 1848.31 / 1869.81 → 1210.39 / 1225.70 | 2406.22 / 2435.31 → 1802.78 / 1816.19 | 772.1 → 740.3 |
| Concrete | 384×256 | 60.40 / 62.04 → 57.72 / 59.25 | 78.47 / 80.43 → 75.20 / 79.68 | 55.9 → 55.9 |
| Concrete | 512² | 156.67 / 159.35 → 125.61 / 137.22 | 197.61 / 202.44 → 169.74 / 173.39 | 141.8 → 141.4 |
| Concrete | 1024² | 565.02 / 572.27 → 400.07 / 406.42 | 704.56 / 712.47 → 582.43 / 596.49 | 527.9 → 528.1 |
| Concrete | 2048² | 1963.61 / 1982.34 → 1420.11 / 1482.45 | 2547.17 / 2555.06 → 2046.37 / 2117.87 | 787.9 → 772.2 |

Warm requests still resolved all six targets with 6 hits and 0 evaluated nodes, cache bytes were unchanged, and the fresh exports and verification pass matched pixels across worker limits. Cold session peak RSS rose by at most 0.6 MiB over baseline (up to 32 MiB lower at 2048²), and fresh-export peaks by at most 0.5 MiB; the parallel path allocates the same single output plane as before. At 512² and 1024², four-worker cold medians improved 1.27–1.49×; one-worker cold medians stayed within 5% of baseline through the unchanged serial path.

### Grouped steps, noise by rows, files side by side

Measured 2026-12-31 on 4 cores of an Intel Xeon at 2.1 GHz (AVX2), 15 GiB of memory, Linux. The static 0.4.0 release against the static build of 0.4.1, `--pbr` including the files, in seconds. Runs alternate between the two; the better of two at 1024², one run at the larger sizes. The machine is shared, so a tenth up or down means nothing.

| Material | 1024² | 2048² | 4096² |
|---|---:|---:|---:|
| `broken_tiles` | 10.30 → 5.59 | 43.38 → 20.13 | 171.95 → 76.62 |
| `cable_sweater` | 6.61 → 3.68 | 26.22 → 12.06 | 115.51 → 59.22 |
| `woodland_floor` | 7.01 → 4.44 | 23.35 → 14.52 | 108.91 → 69.52 |
| `wet_cobbles` | 5.19 → 2.79 | 22.40 → 10.67 | 85.55 → 43.87 |
| `broken_plaster` | 4.41 → 2.18 | 23.00 → 8.89 | 81.10 → 35.12 |
| `weathered_steel` | 3.88 → 2.33 | 17.39 → 10.83 | 66.69 → 38.18 |
| `star_window` | 5.06 → 3.29 | 19.57 → 12.37 | 78.53 → 51.28 |
| `river_stones` | 3.54 → 2.00 | 13.56 → 7.19 | 54.64 → 28.62 |
| `cable_knit` | 3.39 → 1.47 | 11.77 → 4.89 | 56.21 → 28.48 |
| `short_fur` | 3.46 → 2.93 | 12.56 → 10.59 | 26.62 → 20.24 |
| `cut_carpet` | 3.87 → 3.41 | 12.71 → 10.49 | not run |
| `wool_felt` | 5.67 → 5.13 | 18.56 → 15.81 | not run |
| `straw_bed` | 3.18 → 2.59 | 10.20 → 7.87 | not run |
| `mown_lawn` | 2.95 → 2.31 | 9.78 → 7.70 | 30.03 → 19.16 |
| `woolly_sweater` | 9.30 → 5.17 | 27.44 → 14.93 | not run |

Every file of every run is the same byte for byte. Beyond that, all maps and warnings of the 82 example materials match bit for bit at 640×448, 192×128 and 77×240, as do their 16-bit files at 640², 400 random noises, and the [visual checks](visual-regression.md).

Peak memory grows by up to a fifth where many steps wait together (`broken_plaster` at 4096²: 1926 to 2311 MiB) and hardly changes elsewhere. The largest, `broken_tiles` at 4096², goes from 4615 to 4936 MiB.

What gained least: `fibers` takes about nine tenths of the time of fur, carpet and felt and is unchanged. `woodland_floor` and `star_window` spend much of theirs in piles, shapes and warps, which were already spread over all cores and are not faster now.
