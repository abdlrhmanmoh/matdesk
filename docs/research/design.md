# Proposed contract and first acceptance scene

Recommendations only. Illustrative notation, not a parser, engine or existing API.

## Surface language

~~~text
material paving@1(seed:u64=47, joint:mm=6, tone:f32=0.46) {
  sites = cells@1(grid=[12,12], jitter=0.68, seed=seed)
  stone = cobble@1(edge=sites.edge, id=sites.id, joint=joint)
  tint = pixel@1(h=stone.height, id=sites.id) {
    gray(tone + 0.08 * rand_signed(seed, id, 1))
  }
  out height = stone.height
  out base_color = tint
}
~~~

Each binding has a persisted opaque ID plus editable alias; named output sockets and explicit versioned operations. Text is a view of a canonical document, not the sole identity store. On full source replacement match retained aliases or supplied IDs, require explicit rename to preserve identity on ambiguous edits. Save graph schema, operation versions, asset digests, composite definitions/locks, seeds, typed parameters and port references; keep comments/layout outside evaluator identity. Reject cycles including recursive composites, missing ports, ambiguous aliases, nonfinite literals, invalid units and incompatible domains before publishing. Report source spans, node path, expected vs actual and suggested explicit conversion. No ambient files, network, time or host calls.

* Uniform bool/i32/u64/f32/vectors, unit-tagged physical lengths, linear color, fields of scalar/color/normal/ID, RegionTable, StampList and material records. Literal-to-field broadcast only when unambiguous; no automatic gamma, luma, ID interpolation or implicit resize of raster assets. Explicit sampler and domain (extent, physical size, wrap axes, precision, quality). Procedural fields evaluate at requested resolution; frozen raster nodes declare a resampling boundary.
* Pixel body is pure typed expression IR with position, footprint, input handles, sample/LOD, bounded loops and keyed RNG; no output reads or stores elsewhere. Pattern body visits a bounded grid/list/tree and emits transformed shapes/images with ID, blend, order and attributes. Counter key = seed, stable semantic stream, cell/path, draw index. No global random cursor. Sort overlapping stamps by layer then emission index. Both domains have static limits and a runtime fuel/cancel check. Expose cost estimates before execution.
* A composite is a versioned graph with named typed interface, defaults, metadata and local namespaces. Expand for planning while retaining instance paths for inspection. Iteration is an explicit bounded operator with immutable prior state, never a back-edge in the outer graph. Later mesh bakes produce typed field assets keyed by geometry, UV set, tangent basis, cage, sample seed and bake settings; no mesh dependency in 2D kernels.

## Agent protocol and execution

|Call|Proposed semantics|
|---|---|
|eval(base_rev, patch or source, targets, domain, budget, commit)|Validate in isolation, estimate resource use, evaluate requested ancestor closure, return preview handles, diagnostics, cost, diff and revision. Publish only on success and compare-and-swap; dry run has no document effects.|
|inspect(rev, path, query)|Schema, upstream/downstream, expanded composite, inferred units, range/NaN histogram, seam probe, crop, pixel trace, cache key reasons or graph diff. Distinguish metadata-only from chargeable evaluation.|
|tx(begin/apply/commit/abort/checkpoint/undo/redo)|Private working snapshot and expected revision. Atomic durable publication of document plus history pointer; conflicts return changed IDs. Undo creates a new revision. No rollback of external exports.|
|export(rev, outputs, profile, destination)|Pin revision and asset contents; plan at final domain, stage files and manifest in same filesystem, publish new directory atomically without overwrite. Return hashes, dimensions, color transforms, normal convention and height scale.|

Use one bounded Rayon pool; fuse pointwise work, tile local stencils with wrapped halos, materialize shared/resampled fields when cheaper, treat EDT/labeling as global barriers. ROI is not permission to crop a global dependency. Release planes after last reader; count unique resident allocations, reserved scratch, thread-local halos and artifacts separately. At 4096² one f32 plane is 64 MiB, RGBA32F 256 MiB. Preflight peak live set, throttle branches, evict unpinned entries then reject if over budget. Avoid cross-worker floating reduction order differences.

Separate plan cache (structure, types, specialization) from immutable output artifacts. Key each output by canonical typed values, op/IR version, relevant seed, assets, dependencies with socket IDs, composite digest, domain, sampler, quality and numeric backend. Exclude layout and unrelated parameters. Pin a stable digest format and verify manifests; do not include whole document revision in every key. Never reuse preview pixels for final quality by accident. CPU reference first; GPU only after conformance tests.

## Cobblestone 01 — benchmark specification, not results

1. Fixed 1.8 m square, periodic XY, seed 47. Jitter one site per 12×12 cell within ±0.34 cell of center. Warp coordinates with two smooth periodic noise channels (four cycles, 8 mm amplitude); compute winning ID and bisector edge in warped space. Grout width is nominal before warp. For a second fixture use 24×12 over 3.6×1.8 m at 2048×1024.
2. Inside distance d = edge − 3 mm. Mask d>0 with coverage AA; compare raster region statistics against site IDs without assuming bijection. Feed exact interior EDT into a 12 mm smoothstep shoulder, 18 mm nominal height with ±3 mm per-site variation. Add periodic pits and grit using a bounded pattern pass (1024 stamps, radii 1–4 mm); subtract ≤1.5 mm. Apply mean slope blur guided by independent periodic noise, 2 mm max, four extra taps. Keep unfiltered and filtered height taps inspectable.
3. Pixel processor mixes linear gray-brown stone and dark grout, keyed site tint ±0.08 and grit; roughness stone 0.65±0.08, grout 0.9, metal 0. Generate normal from final height, horizon AO at 40 mm. Export sRGB base color, linear roughness/AO/metal, tangent +Y normal, 16-bit linear height with declared [−4,26] mm range and clamp counts; include float reference height and manifest. Render a 3×3 repeat, grazing-light contact sheet and ID/edge/height debug views.
4. Run 256 preview, 1024 baseline, 2048 final and 4096 stress. Record CPU, compiler, flags, worker count, commit, memory budget, graph digest and quality. Separate cold process/empty cache, unchanged warm, tone-only edit, joint edit, seed edit, undo and export with codec time separated. Collect median and p95 over 20 measured trials per case, peak RSS, live plane bytes, hits/misses, pixels recomputed and per-stage wall time. First establish baseline; no invented throughput targets.
5. Gates: same-build repeat and 1 vs N workers produce identical decoded maps; zero nonfinite values; float normal length error <1e−5; flat AO exactly 1. Compare periodic queries at p and p+integer within 1e−5 away from ties; verify wrapped stencils against tiled interior, **not** equality of first/last texels. Compare EDT/IDs to brute force on 17×13; inspect region seams and contact widths. Tone-only change must not recook height/normal/AO; joint change must not regenerate sites. Check committed state survives invalid patch, conflict, cancellation and budget refusal, and failed export leaves no published partial set. Review bevel continuity, repetition and unresolved microdetail visually at each size.
