# Phase 2 task checklist

The [2D.1 baseline](benchmarks.md#results-log) is recorded. Follow the [roadmap order](roadmap.md#follow-up). The [first authoring backlog](authoring-backlog.md) is historical. Unchecked tasks below are not shipped features. Names and signatures are proposals, not parser syntax or API commitments.

For each task, inspect the current implementation and tests, try an editable graph first, and record any new contract in [decisions](decisions.md). Check a box only when its acceptance criteria are met. Link the example, test or measurement and move shipped capabilities into [Available now](roadmap.md#available-now).

## 2D · Performance

- [x] **2D.1 — Establish a baseline.** [Measurements and raw samples](benchmarks.md#results-log) cover the microbenchmark, wall and trim. The 4096² trials are stress checks, not distributions.
- [x] **2D.2 — Optimize a measured bottleneck.** Profiling oak, marble and concrete at 1024² and 2048² showed serial full-plane pointwise arithmetic dominated cold evaluation while expensive kernels already used workers. [`Field::pointwise`](../src/field.rs) now shares the scoped row workers at 512² pixels and above when more than one worker is configured; smaller planes and one-worker runs keep the serial block loop. [Measurements](benchmarks.md#2d2--parallel-pointwise-arithmetic) compare the same host and workload before and after, verify unchanged cache counts and pixels, and report unchanged peak memory. [Decision](decisions.md#pointwise-evaluation).

## 2A · Procedural generation

- [x] **2A.1 — Grain.** [OakGrain](../examples/materials/oak_grain.matdesk) separates fixed staggered board coordinates from seed-driven fibers and knot placement. [Tests](../tests/grain.rs) cover axis transposition, ring spacing, knots, seed isolation and directional variation versus Ridges.
- [x] **2A.2 — Veins.** [MineralVeins](../examples/materials/mineral_veins.matdesk) combines folded bedding planes, periodic warps and the existing cell distance output. No new cellular kernel needed. [Tests](../tests/veins.rs) cover both seams, independent controls and worker parity.
- [x] **2A.3 — Fractures.** [Fractures](../examples/materials/fractures.matdesk) filters hairlines by contact with the main network and exposes `crack`, `chips`, `cut`, `height` and `normal`. [Tests](../tests/fractures.rs) check connectivity with an independent toroidal search, and verify depth and wear edits preserve the mask.
- [ ] **2A.4 — Erosion and deposition (proposed).** Test existing slope and wear tools on limestone first. If insufficient, specify bounded work, periodic transport and a flat-input test before adding a kernel. Show eroded and deposited areas as separate masks.

## 2B · Color authoring

- [x] **2B.1 — Channel correction.** [Reusable graph and example](adjust.md#per-channel-levels) preserve out-of-range residuals. [Tests](../tests/grading.rs) cover neutral settings, channel isolation and reuse of height and normals.
- [x] **2B.2 — Palettes.** [Palette](../examples/materials/palette.matdesk) provides three linear RGB sockets with a movable pivot and per-interval easing. [Tests](../tests/grading.rs) cover stop colors, segment midpoints and single sRGB decoding. The oak, marble and concrete prototypes all rendered at 512² with this graph.
- [ ] **2B.3 — Color controls (proposed).** Evaluate hue, saturation, lightness, brightness, contrast, color balance and temperature. Specify working space, units, neutral settings, gamut behavior and treatment of gray before settling signatures. Include neutral and out-of-range tests.
- [ ] **2B.4 — Reference matching (proposed).** Compare a deterministic palette or statistics transfer with manual controls. Accept only explicitly bound reference images as graph inputs; `--compare` stays display-only. Verify repeatability and define behavior for a constant reference.

## 2C · Placement and scattering (proposed)

- [ ] **2C.1 — Identity and selection.** Define a stable candidate key independent of raster size and worker order. Add explicit variant weights with documented zero and invalid-weight behavior. Check reproducible choices at several resolutions and preserve existing defaults.
- [ ] **2C.2 — Instance controls.** Expose per-instance tint, variation, rotation and independent axis scaling. Separate placement from appearance so tint edits do not change positions. Test seam-crossing stamps and inspect individual IDs.
- [ ] **2C.3 — Distribution.** Compare density-driven placement and bounded collision avoidance on gravel. Test empty and dense masks, collisions across opposite tile edges, deterministic tie-breaking and a hard candidate budget. Report unplaced candidates rather than retrying indefinitely.

## 2E · Material library

- [x] **2E.1 — First releases.** [Oak planks](../examples/oak/README.md), [white marble](../examples/marble/README.md) and [cracked concrete](../examples/concrete/README.md) apply the [material acceptance checklist](material-library.md), have reviewed previews and [visual baselines](visual-regression.md), and pass [recipe tests](../tests/recipes.rs). [Worker sweeps](benchmarks.md#results-log) cover 384×256 and 512²; larger domains and stress runs remain for 2D.2.
- [ ] **2E.2 — Expansion (proposed).** Use terrazzo and gravel to validate 2C, then prioritize the remaining recipes by the distinct workflow each demonstrates. Keep reusable generators separate from finished examples.

## Shared acceptance checks

Preserve version 1 results and CPU-only headless operation. Test deterministic seeds, wrapped boundaries on both axes, rectangular domains and one versus multiple workers. Verify that an appearance-only edit reuses unaffected geometry and relief. For native operations, follow the [contributor checklist](../AGENTS.md) for cache keys, validation, discovery, examples and tests. Run formatting, all-target tests, Clippy and [visual regressions](visual-regression.md) before marking engine work complete.
