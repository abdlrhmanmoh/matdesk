<p align="center">
  <img src="docs/images/matdesk.svg" width="104" alt="Matdesk folded M logo">
</p>
<h1 align="center">Matdesk</h1>
<p align="center"><strong>Write a material as text. Bake it into seamless PBR maps.</strong></p>
<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/cookbook.md">Cookbook</a> ·
  <a href="library/README.md">Generator library</a> ·
  <a href="docs/roadmap.md">Roadmap</a>
</p>

![Matdesk renders of blue stitched canvas, terracotta floor tiles, worn metal plates and cobblestones](docs/images/materials.jpg)

<p align="center">
  <a href="examples/stitched_canvas.matdesk">Stitched canvas</a> ·
  <a href="examples/terracotta/README.md">Terracotta</a> ·
  <a href="examples/brick_wall/README.md">Brick wall</a> ·
  <a href="examples/layers.matdesk">Layered plates</a> ·
  <a href="examples/cobblestone.matdesk">Cobblestone</a>
</p>
<p align="center">
  Phase 2 materials:
  <a href="examples/oak/README.md">Oak planks</a> ·
  <a href="examples/marble/README.md">White marble</a> ·
  <a href="examples/concrete/README.md">Cracked concrete</a>
</p>

Matdesk is a **Rust library and command-line tool** for procedural materials. A `.matdesk` file connects typed operations into a graph. You can render any intermediate field, reuse a pattern across channels, or bake the whole material in one command. Everything runs locally on the CPU, without an editor, GPU or display server.

## Quick start

With [stable Rust](https://rustup.rs/) installed, run these commands from the repository root:

```sh
cargo build --release
target/release/matdesk examples/worn_canvas.matdesk --pbr 512 512 target/canvas
```

Open **`target/canvas/preview.png`** to see the result. The same directory contains six texture maps: `base_color.png`, `normal.png`, `height.png`, `roughness.png`, `metallic.png` and `ao.png`. See [PBR export](docs/pbr.md) for bit depths and color spaces.

To see how the [canvas graph](examples/worn_canvas.matdesk) builds up dirt, render just the `dust` mask:

```sh
target/release/matdesk examples/worn_canvas.matdesk dust 512 512 target/dust.png
```

Change `amount=.43` to `amount=.75` in the `@Dirt` call and rerun both commands. The same mask darkens the cloth, raises its surface and increases roughness.

## Write a graph

Save this as `weave.matdesk`. It combines two bundled generators and uses the resulting height field to calculate a normal map.

```text
matdesk 1
cloth = @Fabric(seed=47,repeats=19)
dust = @Dirt(seed=47,amount=.43)
height = cloth*.42 + dust*.055
normal = height | normal(.006)
```

```sh
target/release/matdesk weave.matdesk normal 512 320 target/weave.png
```

The `|` passes `height` into the first input of `normal`. Replace `normal` in the command with `cloth`, `dust` or `height` to inspect an earlier step. Matdesk evaluates only the bindings needed for the requested output.

## Find a node or example

```sh
target/release/matdesk --nodes textile
target/release/matdesk --inspect Fabric
target/release/matdesk examples/worn_canvas.matdesk --interface
```

`--nodes` searches names and categories. `--inspect` shows a call's types, defaults, ranges and an example. `--interface` lists the inputs, [parameters](docs/subgraphs.md#declared-parameters) and outputs of a graph file. Both accept `--json`.

| Task | Guide | Editable graph |
| --- | --- | --- |
| Place stitches and stamps along a path | [Paths](docs/path.md) · [Splatter](docs/splatter.md) | [Curve scatter](examples/curve_scatter.matdesk) |
| Vary the color of every scattered piece | [Small stamps and identities](docs/splatter.md#small-stamps) | [Leaf litter](examples/leaf_litter.matdesk) |
| Give each tile its own relief | [Regions](docs/regions.md) | [Flood fill](examples/regions.matdesk) |
| Add wear from curvature and occlusion | [Map-driven wear](docs/wear.md) | [Worn paint](examples/wear.matdesk) |
| Mix six channels with one height mask | [Material layers](docs/pbr.md#height-aware-material-mixing) | [Layered plates](examples/layers.matdesk) |
| Set the real size, cut out shapes, glow | [Real-world size and extra maps](docs/pbr.md#real-world-size) | [Leaf card](examples/leaf_card.matdesk) |
| Bring words, logos and pictures | [Words, SVG files and pictures](docs/drawing.md) | [Marked crate](examples/marked_crate.matdesk) |
| Read PNGs and pack data channels | [Raster inputs and outputs](docs/raster.md) | [Bitmap inputs](examples/bitmap.matdesk) |
| Program pixel values and stamp sizes | [Scalar processors](docs/processors.md) | [Embossed dots](examples/processors.matdesk) |

To see and check every step of a graph in one picture, use [`--steps`](docs/inspect.md#every-step-at-once).

For more recipes, see the [cookbook](docs/cookbook.md), [typed graph syntax](docs/subgraphs.md) and [3D inspection guide](docs/inspect.md).

## Let an agent make materials

`matdesk --mcp FOLDER` gives an AI agent four tools: find nodes, write a graph, look at the result and export the maps. It stays inside that folder. See [how to connect it](docs/mcp.md).

## Rust and automation

Use [`Graph`](examples/preview.rs) to build a material in Rust or [`Session`](examples/incremental.rs) to edit bindings and reuse earlier results. Each session has a 512 MiB in-memory cache by default. Nothing is cached on disk.

- **Worker limit:** `--threads N` or `EngineConfig` sets the CPU worker count. The default is available parallelism capped at eight.
- **Diagnostics:** `--error-format json` writes a structured error to stderr. Rust callers can use `error.report()`.
- **API reference:** run `cargo doc --open --no-deps` or read about [incremental evaluation](docs/incremental.md) and [CLI options](docs/cookbook.md#cli-options-and-errors).

## Standalone Linux package

```sh
sh scripts/package-linux.sh
```

This builds `target/package/matdesk-<version>-linux-<arch>/` (run `./matdesk` from that folder; `examples/` and `library/` sit beside it), a `.tar.gz` archive, and — when `appimagetool` is on `PATH` or `APPIMAGETOOL` names it — a `.AppImage`. The bundle includes the release binary, examples, library graphs and documentation.

## Contributing

Read the [contributor guide](AGENTS.md), [current capabilities](docs/roadmap.md) and [design decisions](docs/decisions.md). Before submitting changes, run:

```sh
cargo fmt --check
cargo test --all-targets
cargo clippy --all-targets -- -D warnings
```

## License

Matdesk's original code, documentation and procedural graphs are licensed under the [MIT License](LICENSE).

Third-party material retains its own licensing terms. See [credits and notices](THIRD_PARTY.md).
