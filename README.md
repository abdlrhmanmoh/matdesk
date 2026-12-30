<p align="center">
  <img src="docs/images/matdesk.svg" width="88" alt="Matdesk folded M logo">
</p>
<h1 align="center">Matdesk</h1>
<p align="center"><strong>Materials written as text, baked into seamless PBR maps.<br>Made for AI agents to use, readable for people.</strong></p>
<p align="center">
  <a href="#try-it">Try it</a> ·
  <a href="#connect-an-agent">Connect an agent</a> ·
  <a href="#what-is-in-it">What is in it</a> ·
  <a href="#limits">Limits</a> ·
  <a href="docs/cookbook.md">Cookbook</a>
</p>

[![Painted steel with rust breaking through, on a sphere and up close](docs/images/steel.jpg)](examples/weathered_steel.matdesk)

<p align="center"><sub><a href="examples/weathered_steel.matdesk">Weathered steel</a>. No photos and no scans went into it, only the graph.</sub></p>

<table>
  <tr>
    <td align="center" width="25%"><a href="examples/brick_wall/wall.matdesk"><img src="docs/images/brick.jpg" alt="Brick wall on a sphere"></a><br><sub>Brick wall</sub></td>
    <td align="center" width="25%"><a href="examples/terracotta/floor.matdesk"><img src="docs/images/terracotta.jpg" alt="Terracotta floor on a sphere"></a><br><sub>Terracotta floor</sub></td>
    <td align="center" width="25%"><a href="examples/oak_floor.matdesk"><img src="docs/images/oak.jpg" alt="Oak floor on a sphere"></a><br><sub>Oak floor</sub></td>
    <td align="center" width="25%"><a href="examples/blue_denim.matdesk"><img src="docs/images/denim.jpg" alt="Blue denim on a sphere"></a><br><sub>Blue denim</sub></td>
  </tr>
  <tr>
    <td align="center" width="25%"><a href="examples/broken_plaster.matdesk"><img src="docs/images/plaster.jpg" alt="Broken plaster on a sphere"></a><br><sub>Broken plaster</sub></td>
    <td align="center" width="25%"><a href="examples/marked_crate.matdesk"><img src="docs/images/crate.jpg" alt="Marked crate on a sphere"></a><br><sub>Marked crate</sub></td>
    <td align="center" width="25%"><a href="examples/stained_glass.matdesk"><img src="docs/images/glass.jpg" alt="Stained glass on a sphere"></a><br><sub>Stained glass</sub></td>
    <td align="center" width="25%"><a href="examples/saddle_leather.matdesk"><img src="docs/images/leather.jpg" alt="Saddle leather on a sphere"></a><br><sub>Saddle leather</sub></td>
  </tr>
</table>

Matdesk is a command-line tool, a Rust library and a small server for AI agents. A material is a text file: each line is one step, and steps feed each other like nodes in a graph. Matdesk runs it on the CPU and writes tiling texture maps. There is no editor window, and none is planned. The agent writes the graph, looks at the picture, fixes it and exports.

The spheres on this page come from Matdesk's own preview renderer, rendered larger and scaled down. Click one above to see its graph.

## A whole material

This is a complete file, [`glazed_tiles.matdesk`](examples/glazed_tiles.matdesk), and what it makes:

<p align="center"><img src="docs/images/glazed.jpg" width="440" alt="Glossy blue handmade tiles with pale joints, on a sphere"></p>

```text
matdesk 1
graph GlazedTiles(
  glaze: color = srgb(24,84,142) "Glaze",
  pooled: color = srgb(14,28,70) "Glaze where it is thick"
)
surface(width=.8,height=.8,depth=.004)

t = @Tiles(columns=8,rows=8,joint=.025)
shade = random(t.column,t.row,3)
lean = (random(t.column,t.row,7)-.5)*t.px
waves = fractal(4,16,octaves=4)
sand = fractal(8,170,octaves=3)
side = t.edge+(waves-.5)*.05
clay = smoothstep(side,0,.05)
thin = 1-smoothstep(side,.02,.13)

out height = clay*(.6+lean*.35+waves*.2)+sand*.03
deep = blend(glaze,pooled,shade*1.1+waves*.7-.5)
fired = blend(deep,srgb(168,160,124),thin*thin*.8)
out base_color = blend(srgb(176,168,154),fired,clay)
out roughness = blend(.9,.08+thin*.15,clay)
out metallic = 0
out normal = normal(height,$surface.scale)
out ao = occlusion(height,.02,$surface.scale)
```

`t.edge` is the distance to the joint. It shapes the relief, thins the glaze and decides where the surface is glossy, so all the maps agree. The colors in the header can be changed from outside without touching the file, for example with `--set "glaze=srgb(28,104,84)"`.

## Try it

You need Git and [stable Rust](https://rustup.rs/).

```sh
git clone https://github.com/abdlrhmanmoh/matdesk
cd matdesk
cargo build --release
target/release/matdesk examples/weathered_steel.matdesk --pbr 1024 1024 target/steel
```

`target/steel` now holds the maps, a `preview.png` and a `material.json` that describes them:

![Crops of the base color, normal, height, roughness, metallic and ambient occlusion maps of the steel](docs/images/maps.jpg)

<p align="center"><sub>Base color, normal, height, roughness, metallic, ambient occlusion</sub></p>

```sh
# See it on a sphere
target/release/matdesk examples/weathered_steel.matdesk --view sphere 1024 target/sphere.png
# See and check every step of the graph on one sheet
target/release/matdesk examples/weathered_steel.matdesk --steps 192 target/steps.png
# Look up nodes
target/release/matdesk --nodes textile
target/release/matdesk --inspect Tiles
```

## Connect an agent

```sh
mkdir -p ~/materials
```

Then add Matdesk to your agent's MCP servers, with absolute paths:

```json
{
  "mcpServers": {
    "matdesk": {
      "command": "/path/to/matdesk/target/release/matdesk",
      "args": ["--mcp", "/home/you/materials"]
    }
  }
}
```

The agent gets four tools:

- **`find_nodes`**: a short guide to the language, the nodes and complete materials to start from.
- **`write_graph`**: saves a graph or edits part of one, and reports likely mistakes such as an empty mask.
- **`look`**: a picture of the material, of one step or of every step, next to a reference if there is one.
- **`export_maps`**: writes the maps into a new folder each time.

It works only inside the folder you give it, never deletes anything and needs no network. [More about the server](docs/mcp.md).

<!-- Agent-made examples go here, each with its prompt, time, number of versions, model and thinking level. -->

## What is in it

- **121 base nodes:** noise, shapes, blending, warping, blur, distance, scattering, flood fill, wear, normal and ambient occlusion.
- **60 [ready graphs](library/README.md):** bricks, planks, weaves, wood grain, leather, rock, rust, peeling paint, scratches, leaks, water and more. Each is an editable text file.
- **34 complete materials** an agent can fetch by name and change.
- **Graphs inside graphs:** a graph can expose numbers, colors, text and masks, and be used as one step of another. The broken plaster above is laid over a complete brick material that way, at its real depth.
- **[Text, SVG and PNG](docs/drawing.md):** lettering in the graph, Arabic included, and shapes or pictures from files, all usable for scattering.
- **Glass and more:** optional transmission, opacity, emission and subsurface maps.
- **Control per step:** 8, 16 or 32 [bits](docs/pbr.md#bit-depth), and nearest or smooth sampling where a step moves or stamps a picture.
- **[Export presets](docs/pbr.md#files-for-an-engine):** Blender, glTF, Godot, Unreal, Unity and specular/glossiness, or your own channel packing.
- **Checks:** warnings for empty masks, clipped maps and edges that do not meet when tiled.

The same file, size and version give the same maps, however many cores do the work.

## Limits

- It runs on the CPU only. Large maps take time and memory: 8192 pixels needs several gigabytes.
- The export presets follow the engines' public documentation. They have not been tried inside the engines yet.
- The preview is for judging a material, not a production renderer. It has no cast shadows apart from relief on the sphere.
- Your own fonts must be TrueType (`.ttf`). OpenType `.otf` files are not supported yet.
- Maps are saved as PNG, up to 16 bits per channel.
- Some materials are weaker than others. Moss and snow still look less natural than the ones shown here.

## Learn more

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

There is also a [cookbook](docs/cookbook.md), a description of the [graph language](docs/subgraphs.md) and a guide to the [3D views](docs/inspect.md).

To use Matdesk from Rust, start with [`Graph`](examples/preview.rs) for one render or [`Session`](examples/incremental.rs) to edit a graph and reuse earlier results. `cargo doc --open --no-deps` builds the API reference. For scripts, `--error-format json` writes structured errors and `--threads N` limits the cores. See [incremental evaluation](docs/incremental.md) and the [CLI options](docs/cookbook.md#cli-options-and-errors).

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
