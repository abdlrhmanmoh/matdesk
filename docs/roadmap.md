# Matdesk roadmap

## Available now

- **Core groundwork.** [Located errors and JSON reports](incremental.md#errors), [file versions](subgraphs.md#file-version), single-value uniform fields, an **in-memory, session-scoped** [content-keyed cache](incremental.md#cache) (512 MiB default budget, no disk persistence), configurable worker threads with [panic isolation](decisions.md#threads-and-worker-panics) and a [region](cobblestone.md#region-identity) kind whose random shades survive resolution changes.

- **1M.4: [advanced bevel](cobblestone.md#bevel-controls).** Inward and outward profiles, endpoint smoothing and gray width maps. [Editable comparison](../examples/bevel.matdesk); custom profiles use a downstream curve.

- **1M.3: [nearest source](../README.md#nearest-source).** Periodic gray and color propagation with deterministic ties. [Editable example](../examples/nearest_source.matdesk).

- **1M.2: [call syntax](incremental.md).** Unordered labels, skipped defaults, readable blend and sampling choices, multiline calls and leading pipes. Reordering named arguments preserves cache reuse. Graph parameters remain numeric; no general enum declarations.

- **1M.1: slope filters.** [Mean/min/max and signed scalar slope warp](../README.md#slope-filters) preserve the mean default and explicit XY warp. [Editable example](../examples/slope.matdesk).
- **Unified discovery (70 entries).** [CLI and Rust API](../README.md#discover-and-use-nodes) cover 32 built-in DSL calls, 35 catalog operations and 3 embedded graphs. File-local imports can override these graphs; they are not indexed. No dynamic package discovery.

- [Math and adjustments](adjust.md): 20 catalog entries including grayscale conversion, curves and gradient stops, plus one blend operation with 12 modes.
- [Transforms](transform.md): 11 operations with bilinear, nearest and bicubic sampling.
- [Paths](path.md): path, stroke and curve_layout; use with [Splatter](splatter.md) for seams, rivets and stitches.
- [Starter generators](../library/README.md): Dirt, Stains and Fabric. These are editable graphs, not native nodes.
- [CPU material inspection](inspect.md), [PBR export](pbr.md), [typed subgraphs](subgraphs.md) and in-process [sessions](incremental.md).

## Next, in order

See the [material authoring gap review](node-gap-review.md) for baseline semantics. Preserve old graphs; measure progress by useful editable materials, not menu size.

- **1M — Existing semantics and DSL.** Next (1M.5): add edge width and tolerance controls while preserving the axial difference default. Then extend tonal controls.
- **1N — Sources.** Tileable noises, shapes and gradients.
- **1O — Flood Fill.** Local coordinates, gradients, statistics and mapper on the existing region kind.
- **1P — Placement.** Ordered grid/Tile Sampler separate from random Splatter; add per-instance controls.
- **1Q — Artist graphs.** Reusable grunge, weathering and fabric. Separate placement from appearance; swap weave and aging on stitched canvas without rewiring.
- **1R — Filters and warps.** Directional and multi-pass variants.
- **1S — Normals and channels.** Explicit conventions, conversion, combination and relief quality.
- **1T — Blending.** Height-aware masks and coherent material blends.
- **1U — Raster workflow.** Bitmap inputs, resampling and channel packing.
- **1V — Smart masks.** Derive wear from supplied maps, distinct from generic procedural dirt.
- **1W — Splines.** Continuous mapping along paths.
- **1X — Processors.** Bounded, deterministic pixel and pattern programs.

Deferred research direction, not a current commitment: a compact CPU-only stdio MCP server over sessions (eval, inspect, tx, export), project-relative access and optional contact sheets, as proposed in the [research design](research/design.md). MCP remains deferred; see [decisions](decisions.md#research-snapshots-and-mcp). Track visual regressions on non-square, 512 and 2048 renders. Defer mesh workflows, HDRI and volumes. The [research inventory](research/inventory.md) is not the shipped catalog.
