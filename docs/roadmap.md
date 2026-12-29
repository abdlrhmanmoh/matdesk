# Strata roadmap

## Available now

- [Math and adjustments](adjust.md): 20 catalog entries including grayscale conversion, curves and gradient stops, plus one blend operation with 12 modes.
- [Transforms](transform.md): 11 operations with bilinear, nearest and bicubic sampling.
- [Paths](path.md): path, stroke and curve_layout; use with [Splatter](splatter.md) for seams, rivets and stitches.
- [Starter generators](../library/README.md): Dirt, Stains and Fabric. These are editable graphs, not native nodes.
- [CPU material inspection](inspect.md), [PBR export](pbr.md), [typed subgraphs](subgraphs.md) and in-process [sessions](incremental.md).

## Next, in order

1. **Unified discovery.** Make the original DSL operations, catalog operations and installed graph interfaces searchable from one terse CLI command. Include type, defaults, units and a runnable example on demand. Test the index against the parser. Today `--nodes` only covers catalog operations; `--interface` reads an individual graph.
2. **Artist generator pack.** Build reusable masks for dust in cavities, streaks, chipped paint, scratches and water rings; expand Fabric with twill, knit and irregular threads. Separate placement masks from appearance. Expose seed, scale and a few meaningful controls. Add a native primitive only when a graph cannot express the operation efficiently. Benchmark: clean and aged versions of the same stitched canvas, swapping weave without rewiring the material.
3. **Agent interface.** Wrap the existing session in a CPU-only stdio MCP server with eval, inspect, tx and export. Default to compact replies, optional contact sheets and safe project-relative file access. Test rollback, warm edits, memory limits and token cost before adding more tools.
4. **Fill remaining node gaps by example.** Prioritize directional filtering and slope min/max for wear, region-local gradients and IDs for masonry, and a grid sampler for ordered patterns. Keep random Splatter distinct. Track visual regressions and peak memory on non-square, 512 and 2048 renders.

The [research inventory](research/inventory.md) is upstream reference material, not a list of shipped nodes. Keep the runtime CPU-only. No GPU backend, GUI or mesh importer is required for these milestones.
