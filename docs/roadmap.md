# Matdesk roadmap

**Next action:** Test stable scatter IDs, weighted variants and instance controls on terrazzo and gravel (2C). See the [Phase 2 sequence](#follow-up) and [task checklist](phase-2-backlog.md).

## Available now

- **2D.2 — [Parallel pointwise arithmetic](benchmarks.md#2d2--parallel-pointwise-arithmetic).** Planes from 512² texels evaluate per-texel arithmetic on the configured workers; the released recipes improved 1.25–1.78× at 512²–2048² with unchanged pixels and cache counts.

- **2E.1 — [Released materials](material-library.md).** [Oak planks](../examples/oak/README.md), [white marble](../examples/marble/README.md) and [cracked concrete](../examples/concrete/README.md) expose editable controls, PBR maps, [recipe tests](../tests/recipes.rs) and preview-size [worker measurements](benchmarks.md#results-log).

- **2B.2 — [Three-stop palettes](../examples/palettes.matdesk).** Compare linear and eased intervals without changing the native gradient operation.

- **2B.1 — [Channel levels](adjust.md#per-channel-levels).** Independent black, white and gamma settings in an imported graph with linear RGB sockets.

- **2A.3 — [Connected cracks](../examples/materials/fractures.matdesk).** Edit `width`, `depth` and `wear` independently. A four-connected contact test prunes disconnected hairlines; small branches may disappear on coarse grids.

- **2A.2 — [Mineral veins](../examples/materials/mineral_veins.matdesk).** `width` changes pigment coverage, `bend` deflects the path and `branches` controls the strength of secondary veins.

- **2A.1 — [Oak grain](../examples/materials/oak_grain.matdesk).** Editable board IDs, edge distance, latewood, pores and whorls. Try `--set vertical=1` to swap axes, `--set rings=10` for wider bands or `--set knots=0` for clear wood.

- **2D.1 — [Performance baseline](benchmarks.md#results-log).** Reproducible wall and trim timing, cache and memory measurements.

- **Core groundwork.** [Located errors and JSON reports](incremental.md#errors), [file versions](subgraphs.md#file-version), single-value uniform fields, an **in-memory, session-scoped** [content-keyed cache](incremental.md#cache) (512 MiB default budget, no disk persistence), configurable worker threads with [panic isolation](decisions.md#threads-and-worker-panics) and a [region](cobblestone.md#region-identity) kind whose random shades survive resolution changes.

- **1M.4: [advanced bevel](cobblestone.md#bevel-controls).** Inward and outward profiles, endpoint smoothing and gray width maps. [Editable comparison](../examples/bevel.matdesk); custom profiles use a downstream curve.

- **1M.3: [nearest source](cookbook.md#nearest-source).** Periodic gray and color propagation with deterministic ties. [Editable example](../examples/nearest_source.matdesk).

- **1M.2: [call syntax](incremental.md).** Unordered labels, skipped defaults, readable blend and sampling choices, multiline calls and leading pipes. Reordering named arguments preserves cache reuse. Graph parameters remain numeric; no general enum declarations.

- **1M.1: slope filters.** [Mean/min/max and signed scalar slope warp](cookbook.md#slope-filters) preserve the mean default and explicit XY warp. [Editable example](../examples/slope.matdesk).
- **Unified discovery (127 entries).** [CLI and Rust API](cookbook.md#discover-and-use-nodes) cover 61 built-in DSL calls, 39 catalog operations and 27 embedded graphs. File-local imports can override these graphs; they are not indexed. No dynamic package discovery.

- [Math and adjustments](adjust.md): 22 catalog entries including grayscale conversion, curves and gradient stops, plus one blend operation with 12 modes.
- [Transforms](transform.md): 11 operations with bilinear, nearest and bicubic sampling.
- [Paths](path.md): path, stroke and curve_layout; use with [Splatter](splatter.md) for seams, rivets and stitches.
- [Starter generators](../library/README.md): Dirt, Stains and Fabric. These are editable graphs, not native nodes.
- [CPU material inspection](inspect.md), [PBR export](pbr.md), [typed subgraphs](subgraphs.md) and in-process [sessions](incremental.md).

- **1M.5 — [Edge controls](cobblestone.md#edge-controls).** Wrapped axial reach and contrast tolerance with unchanged defaults. See the [comparison](../examples/edges.matdesk).

- **1M.6 — [Tone controls](adjust.md#tone-controls).** Output-range compression and feathered band selection. See the [comparison graph](../examples/tone.matdesk).

- **1M.7 — [Shaping comparison](adjust.md#shaping-comparison).** Composed levels, output black and white, hard and eased scans. [Editable example](../examples/shaping.matdesk).

- **1N — [Tileable sources](sources.md).** Periodic cosine gradient and two editable generators for folded noise and rounded studs. [Example](../examples/sources.matdesk).

- **1O — [Flood Fill tools](regions.md).** Local U/V, directional gradients, area, gray statistics and fitted gray patterns on the existing region grid. [Example](../examples/regions.matdesk).

- **1P — [Ordered placement](splatter.md#ordered-grids).** Grid layout with stagger, jitter, density, size and rotation maps; share it across gray and color passes. [Example](../examples/grid.matdesk).

- **1Q — [Artist graphs](../library/README.md#stitched-canvas).** Twill, Grunge and [stitched canvas](../examples/stitched_canvas.matdesk) with separately editable placement, weave and aging.

- **1R — [Filters and warps](grayscale.md#directional-filters-and-flow).** Symmetric directional mean/min/max and multi-step XY flow with a single source lookup. [Comparison](../examples/flow.matdesk).

- **1S — [Normals and channels](pbr.md#normals-and-channels).** Sobel option, typed normal encoding and decoding, reoriented detail and RGB channel access. [Comparison](../examples/channels.matdesk).

- **1T — [Height-aware blending](pbr.md#height-aware-material-mixing).** Height-biased coverage, normalized normal mixing and a reusable six-channel [material blend](../examples/materials/height_mix.matdesk).

- **1U — [Raster workflow](raster.md).** Explicit gray8/16 and RGB8 PNG bindings, periodic resampling and raw RGB8 channel packing. [Example](../examples/bitmap.matdesk).

- **1V — [Smart masks](wear.md).** Abrasion and deposits from supplied curvature, visibility and variation. [Worn paint](../examples/wear.matdesk) uses the same graph with procedural inputs.

- **1W — [Splines](path.md#continuous-mapping).** Continuous gray and color mapping by arc length on straight and smooth paths. [Trim example](../examples/curve_map.matdesk).

- **1X — [Processors](processors.md).** Bounded, seeded gray pixel programs and grid stamp size programs. [Embossed dots](../examples/processors.matdesk).

- **[Material authoring](authoring.md).** Division, field negation, variadic min/max, sRGB bytes and local definitions. CLI help, parameter overrides, reference pairs, watch mode and rectangular views. Physical normal aspect, wrapped sampling, per-piece randomness, gradient noise and the editable Bricks layout. [Compact wall](../examples/brick_wall/compact.matdesk) and [visual regression checks](visual-regression.md).

## Verification through 1X

`cargo test --all-targets` passed 197 tests. The processor example rendered height at 384×256. Processor tests cover wrapped taps, one versus four workers, selective cache invalidation, rejected edits and overflow. The trim example rendered base color at 384×256 and height at 512² and 2048². Formatting and Clippy with warnings denied passed. Render smoke checks included [grid height](../examples/grid.matdesk) at 512² and 2048², [worn paint](../examples/wear.matdesk) at 384×256 and 512², and the supplied-map workflow in [wear](wear.md). These are functional checks, not benchmark results or a pixel-diff baseline.

## Follow-up

See the [material authoring gap review](node-gap-review.md) for baseline semantics. Preserve old graphs; measure progress by useful editable materials, not menu size.

The [brick wall backlog](authoring-backlog.md) now has [working examples](authoring.md). Watch mode tracks transitive imports, bitmap bindings and reference images. AO and curvature support the same physical aspect as normals. [Visual checks](visual-regression.md) cover 48 output/domain combinations, including the three released materials.

### Phase 2 plan

The letters identify workstreams, not execution order. **Planned** means a next task, not shipped functionality. **Proposed** means a candidate to evaluate against a material or measurement. The [backlog](phase-2-backlog.md) gives acceptance criteria.

| Order | Status | Workstream | Deliverable |
|---|---|---|---|
| 1 | Done | 2D · Performance | [Baseline timings and memory](benchmarks.md#results-log) before engine changes. |
| 2 | Done | 2A · Procedural generation | Editable grain, vein and fracture prototypes. Erosion remains a separate proposal. |
| 3 | Done | 2B · Color | Channel correction, editable palettes and linear color tests. |
| 4 | Done | 2E · First materials | Released [oak, marble and concrete](material-library.md) as editable acceptance examples for 2A and 2B. |
| 5 | Proposed | 2C · Placement | Test stable scatter IDs, weighted selection and instance controls on terrazzo and gravel. |
| 6 | Done | 2D · Optimization | [Profiled at 1024²–2048²](benchmarks.md#2d2--parallel-pointwise-arithmetic) and parallelized full-plane pointwise arithmetic. |
| 7 | Proposed | 2E · Library expansion | Review and publish the remaining materials individually. |

### Deferred

Keep the renderer CPU-first. A GPU backend and graphical node editor are outside Phase 2. General enum parameters remain deferred.

Deferred research direction, not a current commitment: a compact CPU-only stdio MCP server over sessions (eval, inspect, tx, export), project-relative access and optional contact sheets, as proposed in the [research design](research/design.md). MCP remains deferred; see [decisions](decisions.md#research-snapshots-and-mcp). Track visual regressions on non-square, 512 and 2048 renders. Defer mesh workflows, HDRI and volumes. The [research inventory](research/inventory.md) is not the shipped catalog.
