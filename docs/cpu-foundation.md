# Phase 1: CPU foundation decisions

> This describes the original uncached `Graph` API. For Phase 1B edits and cache lifetime see [incremental sessions](incremental.md).

**Interaction cost is a design priority.** Take inspiration from Sculta's compact workflow rather than assuming Blender-style scene round trips. Aim for low token use and fast selective evaluation: compact defaults, opt-in detail, batch graph edits and request only the outputs needed. Today Rust callers can build multiple nodes before evaluating multiple targets together. No protocol, transactional edit API or measured latency/token comparison is implied.

## Sampling and repeatability

A field owns one nonempty row-major plane of finite f32 values, with independent width and height. Construction checks storage layout and length. UV increases with column and row. Integer UVs are tile boundaries: convert each reduced coordinate to texel space with UV × extent − 0.5, then wrap both neighboring indices independently. Interpolate in f64 before returning f32. The seam blends adjacent texels; opposing edge texels need not match.

Noise instead places lattice points at integer multiples of the reciprocal period, with cubic smoothstep weights. Hash the wrapped integer pair and seed using the SplitMix64 mixing function (Steele, Lea and Flood), taking 24 high bits. No global RNG or evaluation-order dependence. Render at texel centers. Target same-build repeatability, not a serialized compatibility guarantee. A period of one is constant along that axis.

## Graph lifetime

One output type for now: grayscale field. The Rust enum fixes arity and parameter types; scalar constants broadcast across the domain. Insert dependencies first. Immutable bindings rule out cycles and make insertion order topological. An iterative backward walk collects unique ancestors; sorting their indices schedules them without scanning unrelated nodes. A run owns all computed fields for inspection and borrows names from its graph. Dropping it releases the results. Arithmetic overflow fails the run rather than silently saturating.

This trades memory for simplicity: approximately four bytes per pixel per evaluated node. Constants, solid colors and anything computed only from them hold a single value instead of a plane. `Node::spreads` in `src/pbr.rs` decides which operations qualify: a uniform input must give the same bits at every texel. `Field::pixels()` therefore returns a small `Pixels` view, not a slice: index it, iterate it, ask for `uniform()` or copy with `to_vec()`. For last-use release and bounded reuse across runs see [sessions](incremental.md). Noise, transforms, warps, blurs, cells, bevel profiles, slope filters, relief and inspection split rows among up to eight scoped threads (`src/parallel.rs`); each pixel is a pure function, so output bits do not depend on thread count. Small fields, simple arithmetic, distance transforms, strokes, flood fill and splatting stay serial. There is no persistent cache. Use modest domains. Preview quantization belongs to the example, not the engine.
