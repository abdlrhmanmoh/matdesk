# Phase 2 task checklist

Start with **2D.1**, then follow the [roadmap order](roadmap.md#follow-up). The [first authoring backlog](authoring-backlog.md) is historical. Unchecked tasks below are not shipped features. Names and signatures are proposals, not parser syntax or API commitments.

For each task, inspect the current implementation and tests, try an editable graph first, and record any new contract in [decisions](decisions.md). Check a box only when its acceptance criteria are met. Link the example, test or measurement and move shipped capabilities into [Available now](roadmap.md#available-now).

## 2D · Performance

- [ ] **2D.1 — Establish a baseline (planned).** Run the existing microbenchmark, then extend coverage to real materials using the [benchmark protocol](benchmarks.md). Record cold, warm and edit costs, cache behavior, worker scaling and peak memory. Publish reproducible observations, including skipped or failed cases, before changing kernels.
- [ ] **2D.2 — Optimize a measured bottleneck (proposed).** After the first materials land, profile the slowest or most memory-intensive stage. Consider pointwise fusion, releasing intermediates after their last reader or reusing scratch buffers. Compare against the same workload and machine. Report timing and memory tradeoffs, verify cache invalidation and preserve named intermediate inspection. Do not merge a change solely on an isolated speedup if material renders regress.

## 2A · Procedural generation

- [ ] **2A.1 — Grain (planned).** Prototype elongated fibers and growth rings with `gradient_noise`, coordinate fields and wrapped sampling. Test a ridged multifractal composition against the existing Ridges generator. Oak must expose direction, spacing and knot variation without baking a bitmap. Check that changing the seed varies the grain without moving plank boundaries.
- [ ] **2A.2 — Veins (planned).** Combine periodic domain warping, ridges and cellular distances for marble. Expose separate controls for vein width, bend and fine branches. Verify that crossing a tile edge does not terminate a vein. Document any missing cellular output before proposing a native variant.
- [ ] **2A.3 — Fractures (planned).** Prototype connected branching cracks and chipped shoulders for concrete. Separate crack width, depth and edge wear. Inspect the mask, height and normal independently; increasing depth must not move the crack network.
- [ ] **2A.4 — Erosion and deposition (proposed).** Test existing slope and wear tools on limestone first. If insufficient, specify bounded work, periodic transport and a flat-input test before adding a kernel. Show eroded and deposited areas as separate masks.

## 2B · Color authoring

- [ ] **2B.1 — Channel correction (planned).** Prototype `channel` → `levels` or `curve` → `rgb_channels` as a reusable graph. An identity setting must preserve linear RGB. Editing red must leave green, blue and unrelated relief outputs unchanged.
- [ ] **2B.2 — Palettes (planned).** Test reusable palettes and gradient interpolation on the first three materials. Compare stop colors at endpoints and midpoints, and verify that sRGB byte values are decoded only once. Preserve existing gradient defaults.
- [ ] **2B.3 — Color controls (proposed).** Evaluate hue, saturation, lightness, brightness, contrast, color balance and temperature. Specify working space, units, neutral settings, gamut behavior and treatment of gray before settling signatures. Include neutral and out-of-range tests.
- [ ] **2B.4 — Reference matching (proposed).** Compare a deterministic palette or statistics transfer with manual controls. Accept only explicitly bound reference images as graph inputs; `--compare` stays display-only. Verify repeatability and define behavior for a constant reference.

## 2C · Placement and scattering (proposed)

- [ ] **2C.1 — Identity and selection.** Define a stable candidate key independent of raster size and worker order. Add explicit variant weights with documented zero and invalid-weight behavior. Check reproducible choices at several resolutions and preserve existing defaults.
- [ ] **2C.2 — Instance controls.** Expose per-instance tint, variation, rotation and independent axis scaling. Separate placement from appearance so tint edits do not change positions. Test seam-crossing stamps and inspect individual IDs.
- [ ] **2C.3 — Distribution.** Compare density-driven placement and bounded collision avoidance on gravel. Test empty and dense masks, collisions across opposite tile edges, deterministic tie-breaking and a hard candidate budget. Report unplaced candidates rather than retrying indefinitely.

## 2E · Material library

- [ ] **2E.1 — First releases (planned).** Build oak planks, white marble and cracked concrete after 2A.1–3 and 2B.1–2. Apply the [material acceptance checklist](material-library.md) to each. Add the graphs to the real-material benchmark set.
- [ ] **2E.2 — Expansion (proposed).** Use terrazzo and gravel to validate 2C, then prioritize the remaining recipes by the distinct workflow each demonstrates. Keep reusable generators separate from finished examples.

## Shared acceptance checks

Preserve version 1 results and CPU-only headless operation. Test deterministic seeds, wrapped boundaries on both axes, rectangular domains and one versus multiple workers. Verify that an appearance-only edit reuses unaffected geometry and relief. For native operations, follow the [contributor checklist](../AGENTS.md) for cache keys, validation, discovery, examples and tests. Run formatting, all-target tests, Clippy and [visual regressions](visual-regression.md) before marking engine work complete.
