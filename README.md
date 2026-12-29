# Strata

A headless procedural material authoring engine in Rust. Artists and agents will wire typed nodes in code, inspect intermediate results and bake reproducible PBR maps. No editor or display server required.

**Status:** Phase 1K: [reusable paths, strokes and scatter-on-curve layouts](docs/path.md), [math, adjustments and color blend modes](docs/adjust.md), [periodic 2D transforms](docs/transform.md) with selectable bilinear, nearest or bicubic resampling, [seeded Splatter](docs/splatter.md), [reusable graphs with typed field sockets](docs/subgraphs.md), [CPU 3D inspection](docs/inspect.md), [editable PBR maps and flat preview](docs/pbr.md), incremental sessions and PNG rendering. Pure Rust, single-threaded. No GUI, server or disk cache.

## Try it

With stable Rust, render the [editable ceramic tile](examples/ceramic.strata) or inspect an intermediate field:

```sh
cargo run --release -- examples/forest_floor.strata --view quad 384 target/forest-quad.png
cargo run --release -- examples/leaves/leaf.strata --interface
cargo run --release -- examples/leaves/pair.strata autumn.base_color 512 512 target/autumn.png
cargo run --release -- examples/cobblestone.strata --view quad 384 target/quad.png
cargo run --release -- examples/cobblestone.strata --pbr 768 768 target/pbr
cargo run --release -- examples/cobblestone.strata height 768 768 target/cobblestone.png
cargo run --release -- examples/ceramic.strata tile 768 768 target/ceramic.png
target/release/strata - chips 512 320 target/chips.png < examples/ceramic.strata
cargo run --release -- examples/adjustments.strata base_color 512 512 target/adjustments.png
cargo run --release -- examples/transforms.strata height 512 512 target/transforms.png
cargo run --release -- examples/transforms.strata pixelated 512 512 target/pixelated.png
cargo run --release -- examples/curve_scatter.strata height 512 512 target/curve.png
cargo run -- --nodes transform
```

See [cells, distance and regions](docs/cobblestone.md), [math and adjustments](docs/adjust.md), [2D transforms](docs/transform.md), [paths](docs/path.md) and [CLI and grayscale nodes](docs/grayscale.md) for units, signatures and limitations. `strata --nodes [FILTER]` lists the catalog-driven operations without evaluating a file.

Other examples and checks:

```sh
cargo test
cargo run --example preview
cargo run --example incremental
cargo run --release --example bench
```

The [example](examples/preview.rs) writes or replaces `preview.pgm` in the working directory: a seamless 320×200 grayscale tile. It combines two seeded noise fields with a scalar weight, multiply, add and clamp.

Use `Graph::insert` in dependency order, then `Graph::evaluate` with target names, width and height. Inspect computed fields with `Run::get` (scalar), `Run::color` or `Run::normal` and execution order with `Run::evaluated`. Only requested nodes and their ancestors run, once each per call.

For repeated edits, use `Session::apply("n=noise(47,8); out=n*.7 | clamp(0,1)")` on a mutable session and call `session.evaluate(&["out"], 320, 200)`. Later patches replace only the named bindings.

- [Session API, compact syntax and benchmark](docs/incremental.md)
- [CPU foundation decisions and sampling conventions](docs/cpu-foundation.md)

- [Research index and reuse decisions](docs/research/README.md)
- [Proposed graph, agent protocol and cobblestone benchmark](docs/research/design.md)
- [Contributor and agent instructions](AGENTS.md)

The [cobblestone material](examples/cobblestone.strata) demonstrates map generation, not the full proposed benchmark.
