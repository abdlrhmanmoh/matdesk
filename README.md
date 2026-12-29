# Matdesk

[Roadmap](docs/roadmap.md) · [Material authoring gaps](docs/node-gap-review.md)

A headless procedural material authoring engine in Rust. Artists and agents wire typed nodes in code, inspect intermediate results and bake reproducible PBR maps. No editor or display server required.

**Status:** CPU-only Rust library and CLI. Expensive kernels and inspection use up to eight threads by default, configurable with `--threads N` or `EngineConfig`. Evaluated fields are cached in memory per `Session` (512 MiB default budget); there is no persistent disk cache, GUI or MCP server. [Current features and roadmap](docs/roadmap.md) · [Decisions and non-scope](docs/decisions.md) · [Artist generators](library/README.md) · [Typed graphs](docs/subgraphs.md) · [Splatter](docs/splatter.md) · [3D inspection](docs/inspect.md) · [PBR export](docs/pbr.md)

## Quick material

Combine [Dirt, Stains and Fabric](library/README.md) in an [editable canvas material](examples/worn_canvas.matdesk). From the repository root:

```sh
cargo run --release -- examples/worn_canvas.matdesk --pbr 512 512 target/canvas
target/release/matdesk library/stains.matdesk --interface
target/release/matdesk examples/curve_scatter.matdesk --view quad 384 target/stitches.png
```

For a [stitched variant](examples/stitched_canvas.matdesk), [swap Twill and Grunge](library/README.md#stitched-canvas) without changing the seam layout.

## Map-driven wear

[Worn paint](examples/wear.matdesk) derives abrasion and deposits from curvature and ambient visibility. [Use your own maps](docs/wear.md#supplied-maps) with the same graph.

## Bitmap inputs and packed maps

Bind an opaque PNG to a required graph input with `--bitmap NAME MODE FILTER FILE`. Use `--data` for packed RGB8 without sRGB conversion. [Round-trip walkthrough and Rust API](docs/raster.md) · [Example](examples/bitmap.matdesk)

## Material layers

[Layered plates](examples/layers.matdesk) uses one `height_mask` to mix all six PBR channels with a [reusable typed graph](examples/materials/height_mix.matdesk). See [height-aware mixing](docs/pbr.md#height-aware-material-mixing).

## Normals and channels

`normal(height,.025,filter=sobel)` smooths height derivatives. Use `normal_combine(base,detail)` to orient detail over a base normal. [Typed conversions and RGB channels](docs/pbr.md#normals-and-channels) · [PBR example](examples/channels.matdesk)

## Directional filters and flow

Use `directional_blur(input,.035,30)` to brush a gray field along a line, or `flow_warp(input,x,y,.2,steps=6)` to trace signed XY displacements. [Sampling details](docs/grayscale.md#directional-filters-and-flow) · [Comparison](examples/flow.matdesk)

## Ordered placement

`grid_layout(6,8,stagger=.5,scale=.95)` lays out a running bond. Reuse it across `splatter` passes for color and relief. [Grid controls](docs/splatter.md#ordered-grids) · [Editable example](examples/grid.matdesk)

## Flood Fill tools

Use `parts = flood_fill(mask)`, then `region_gradient(parts,45)` for local slopes or `region_map(parts,wave(3,1))` to fit stripes to each piece. See [measurements and mapping](docs/regions.md) and the [relief example](examples/regions.matdesk).

## Tileable sources

Use `wave(3,2,phase=.125)` for diagonal bands, `@Ridges(seed=61)` for folded noise or `@Studs(repeats=5)` for repeating relief. See [source controls](docs/sources.md) and the [combined material](examples/sources.matdesk).

## Tone controls

Select midtones with a soft transition, then limit the roughness range:

```text
stone = noise(47,5,4)
roughness = stone | histogram_band(.4,.6,feather=.15) | histogram_compress(.32,.78)
```

Compare [input stretch and output compression](examples/tone.matdesk) or see [tone controls](docs/adjust.md#tone-controls).

See also the [levels and curve comparison](examples/shaping.matdesk).

## Edge detection

Try `source | edge_detect(width=3,tolerance=.08)` to compare up to three texels in each axial direction and keep only differences above .08. See [edge controls](docs/cobblestone.md#edge-controls) and the [comparison graph](examples/edges.matdesk).

## Bevel

`bevel(mask,.085)` keeps the original smooth inward shoulder. Try `mask | bevel(.085,side=outward,profile=round)` to extend the rim into the background, or `mask | bevel(.085,width_map=grain,smoothing=.4)` for a varying shoulder. Radius is a positive fraction of the shorter side. Compare [editable profiles](examples/bevel.matdesk) and see [width, smoothing and custom curves](docs/cobblestone.md#bevel-controls).

```sh
cargo build --release
for n in classic ramp rounded bowl crown outside soft varied custom; do
  target/release/matdesk examples/bevel.matdesk "$n" 384 256 "target/bevel-$n.png"
done
```

## Nearest source

`nearest_source(mask,source)` copies a gray or linear RGB sample from the nearest foreground texel (`mask > .5`). Use the same mask to extend pigment and height together, as in [this editable graph](examples/nearest_source.matdesk):

```sh
cargo run --release -- examples/nearest_source.matdesk base_color 384 256 target/nearest-color.png
target/release/matdesk examples/nearest_source.matdesk height 384 256 target/nearest-height.png
```

Distance is Euclidean in square texels, with X wrapping at the width and Y at the height, including across corners. There is no radius or cutoff. Among equally near periodic copies, choose the largest signed Y offset (down), then the largest signed X offset (right). Foreground samples stay unchanged; a full mask copies all samples and an empty mask gives zero or black. Only values propagate, not region labels.

The CPU transform scans rows then builds a lower envelope per column, taking linear time in the pixel count. Each call computes its own nearest sites; the session caches the output. For a capped scalar distance use `distance(mask,cap)`; for an inward shoulder use `bevel(mask,radius)`. Both lengths remain fractions of the shorter side.

## Slope filters

Compare `cut`, `grown` and `soft` in [chipped relief](examples/slope.matdesk):

```sh
target/release/matdesk examples/slope.matdesk height 384 256 target/slope.png
```

- `slope_blur(input,guide,radius,samples,mode=blur)` averages the center and 1–32 uphill taps. Use `mode=min` to erode bright details or `mode=max` to expand them. Radius is 0–0.25 of the shorter side.
- `slope_warp(input,guide,amount)` samples just the displaced endpoint. Positive amounts sample uphill, negative downhill (−0.25 to 0.25 of the shorter side). For explicit XY displacement in UV units keep using `warp(input,x,y,amount)`.

Both use wrapped grayscale fields and the guide's central difference at the original pixel. Flat guides leave the input unchanged; a unit change over the requested distance reaches full travel.

## More examples

With stable Rust, render the [editable ceramic tile](examples/ceramic.matdesk) or inspect an intermediate field:

```sh
cargo run --release -- examples/forest_floor.matdesk --view quad 384 target/forest-quad.png
cargo run --release -- examples/leaves/leaf.matdesk --interface
cargo run --release -- examples/leaves/pair.matdesk autumn.base_color 512 512 target/autumn.png
cargo run --release -- examples/cobblestone.matdesk --view quad 384 target/quad.png
cargo run --release -- examples/cobblestone.matdesk --pbr 768 768 target/pbr
cargo run --release -- examples/cobblestone.matdesk height 768 768 target/cobblestone.png
cargo run --release -- examples/ceramic.matdesk tile 768 768 target/ceramic.png
target/release/matdesk - chips 512 320 target/chips.png < examples/ceramic.matdesk
cargo run --release -- examples/adjustments.matdesk base_color 512 512 target/adjustments.png
cargo run --release -- examples/transforms.matdesk height 512 512 target/transforms.png
cargo run --release -- examples/transforms.matdesk pixelated 512 512 target/pixelated.png
cargo run --release -- examples/curve_scatter.matdesk height 512 512 target/curve.png
cargo run -- --nodes transform
```

Use `pixel_processor(0,7,u,2,v,1,wave,1)` for diagonal bands and `pattern_processor` to program stamp sizes. See [scalar instructions](docs/processors.md) and [embossed dots](examples/processors.matdesk).

Use `route | curve_map(wave(1,1),.08,12)` for a continuous patterned cord, or `curve_layout` for separate stamps. Try the [trim example](examples/curve_map.matdesk) and [mapping guide](docs/path.md#continuous-mapping).

See [cells, distance and regions](docs/cobblestone.md), [math and adjustments](docs/adjust.md), [2D transforms](docs/transform.md), [paths](docs/path.md) and [CLI and grayscale nodes](docs/grayscale.md) for units, signatures and limitations. Use `--interface` on a graph file to inspect its sockets.

## Writing calls

```text
grain = noise(x=6, seed=47) # y defaults to x
    |> rotate(30, resample=nearest)
result = blend_mode(
    mode=overlay, mask=.6,
    b=gradient(), a=grain)
    | clamp(max=1, min=0)
```

Use positional arguments, then name controls in any order. Skip optional controls by naming later ones. Pipes fill the first native input; [graph calls](docs/subgraphs.md) use named arguments and leave exactly one field open for a pipe. Calls can span lines; begin a continuation with `|` or `|>`. See [binding and continuation rules](docs/incremental.md), [blend modes](docs/adjust.md) and [sampling filters](docs/transform.md). Numeric mode and filter codes still work. Start saved files with `matdesk 1` to [pin the language version](docs/subgraphs.md#file-version).

## Discover and use nodes

`matdesk --nodes [FILTER]` searches names and categories (ASCII case-insensitive substring). The 94 entries are **49 built-in DSL calls, 38 catalog calls and 7 editable graphs**, not 94 kernels. Operators such as `*` are syntax for existing calls. `--inspect NAME` gives types, defaults, enforced numeric ranges, cross-argument rules, units in context and a standalone DSL example without rendering. Discovery ignores local overrides; DSL names remain case-sensitive.

```sh
matdesk --nodes noise
matdesk --nodes @          # bundled graphs only
matdesk --nodes weathering # Dirt, Stains and Grunge
matdesk --nodes textile    # Fabric and Twill
matdesk --inspect Dirt     # @Dirt also works
printf 'cloth=@Fabric(); soil=@Dirt(); result=cloth+soil*.1\n' | matdesk - result 256 160 worn.png
```

Use `matdesk::discovery::nodes("")` or `matdesk::discovery::inspect("Dirt")` from Rust. The immutable index is built once on demand; no filesystem search or pixel evaluation. The original `catalog()` and `describe_node()` still cover just the catalog. See [generator conventions and trusted overrides](library/README.md).

## CLI options and errors

Global options may appear before or after the command; `--` ends option parsing.

- `--bitmap NAME MODE FILTER FILE` supplies a required gray or color input. Repeat for multiple files. [PNG formats and filters](docs/raster.md#inputs).
- `--threads N` sets the worker limit including the calling thread, `1..=256` (default: available parallelism capped at eight). Rust callers can use `EngineConfig::new(N).run(|| ...)`. Results never depend on the worker count. A worker panic fails the run cleanly as `Error::WorkerPanic`.
- `--error-format text|json` selects stderr diagnostics. The default text line is unchanged: `matdesk: line 2, b (blur): blur sigma in 0..=0.25`. JSON prints one object on stderr with fields `kind`, `message`, `text`, `node`, `call`, `graph`, `line`, `file`; missing context is `null`. Rust callers get the same view from `error.report()` (`ErrorReport`), documented in [error and CLI contracts](docs/decisions.md#errors-and-cli).
- There is no batch or continue-on-error CLI mode: each invocation runs one command and exits nonzero on error. Use a shell loop or a Rust `Session` for multiple files.

Other examples and checks:

```sh
cargo test
cargo run --example preview
cargo run --example incremental
cargo run --release --example bench
```

The [example](examples/preview.rs) writes or replaces `preview.pgm` in the working directory: a seamless 320×200 grayscale tile. It combines two seeded noise fields with a scalar weight, multiply, add and clamp.

Use `Graph::insert` in dependency order, then `Graph::evaluate` with target names, width and height. Inspect computed fields with `Run::get` (scalar), `Run::color`, `Run::normal` or `Run::region` and execution order with `Run::evaluated`. Only requested nodes and their ancestors run, once each per call.

Failures name the binding, operation and line, e.g. `line 2, b (blur): blur sigma in 0..=0.25`. See [errors](docs/incremental.md#errors) and [CLI/JSON contracts](docs/decisions.md#errors-and-cli).

For repeated edits, use `Session::apply("n=noise(47,8); out=n*.7 | clamp(0,1)")` on a mutable session and call `session.evaluate(&["out"], 320, 200)`. Later patches replace only the named bindings. Results are [cached in memory per session by content](docs/incremental.md#cache), so undo and earlier resolutions are reused; `evaluate_outputs` is the cheapest call at large sizes. Nothing is persisted to disk.

- [Session API, compact syntax and benchmark](docs/incremental.md)
- [CPU foundation decisions and sampling conventions](docs/cpu-foundation.md)

- [Research index and reuse decisions](docs/research/README.md)
- [Proposed graph, agent protocol and cobblestone benchmark](docs/research/design.md)
- [Contributor and agent instructions](AGENTS.md)

The [cobblestone material](examples/cobblestone.matdesk) demonstrates map generation, not the full proposed benchmark.

## License

Unless otherwise noted, Matdesk's original code, documentation and procedural graphs are available under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your choice.

Third-party material retains its own licensing terms. See [credits and notices](THIRD_PARTY.md).
