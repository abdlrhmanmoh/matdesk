<p align="center">
  <img src="docs/images/matdesk.svg" width="88" alt="Matdesk folded M logo">
</p>
<h1 align="center">Matdesk</h1>
<p align="center"><strong>Materials written as text, baked into seamless PBR maps.<br>Made for AI agents to use, readable for people.</strong></p>
<p align="center">
  <a href="#made-by-an-agent">Made by an agent</a> ·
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

## Made by an agent

An agent made these materials through Matdesk's MCP server, one prompt each. The graphs are exactly as it left them. The first five came from words alone, the [cable knit](#from-a-photo) below from a photo.

<table>
  <tr>
    <td align="center" width="50%" rowspan="2"><a href="examples/agent/brass_hatch.matdesk"><img src="docs/images/agent_brass_hatch.jpg" alt="Brass hatch on a sphere"></a><br><sub>Brass hatch</sub></td>
    <td align="center" width="25%"><a href="examples/agent/walnut_parquet.matdesk"><img src="docs/images/agent_walnut_parquet.jpg" alt="Walnut parquet on a sphere"></a><br><sub>Walnut parquet</sub></td>
    <td align="center" width="25%"><a href="examples/agent/sandstone_wall.matdesk"><img src="docs/images/agent_sandstone_wall.jpg" alt="Sandstone wall on a sphere"></a><br><sub>Sandstone wall</sub></td>
  </tr>
  <tr>
    <td align="center" width="25%"><a href="examples/agent/wool_blanket.matdesk"><img src="docs/images/agent_wool_blanket.jpg" alt="Wool blanket on a sphere"></a><br><sub>Wool blanket</sub></td>
    <td align="center" width="25%"><a href="examples/agent/arabic_sign.matdesk"><img src="docs/images/agent_arabic_sign.jpg" alt="Arabic street sign on a sphere"></a><br><sub>Arabic street sign</sub></td>
  </tr>
</table>

| Material | Minutes | Versions | Started from |
| --- | --- | --- | --- |
| [Brass hatch](examples/agent/brass_hatch.matdesk) | 5.9 | 4 | New graph, with the ready graphs TreadPlate, Grime, CavityDirt, Scratches and Smudges |
| [Walnut parquet](examples/agent/walnut_parquet.matdesk) | 12.8 | 6, one of them refused | The complete material `oak_floor`, adapted, with WoodGrain and Smudges |
| [Sandstone wall](examples/agent/sandstone_wall.matdesk) | 8.1 | 4 | New graph on Courses, after reading `limestone_paving` |
| [Wool blanket](examples/agent/wool_blanket.matdesk) | 8.7 | 4 | New graph on Cloth |
| [Arabic street sign](examples/agent/arabic_sign.matdesk) | 7.8 | 4 | New graph with Scratches and Grime, and the rust runs of `rusting_paint`, adapted |

**Model:** Astra 6.3. **Thinking level:** High.

Minutes run from the first call to Matdesk to the last step, by the computer's clock, checks and export included. The brass was made alone. The other four were made in parallel, so their times overlap. Versions count every graph the agent sent, refused ones too.

<details>
<summary>The prompts</summary>

**Brass hatch**

> Use the matdesk MCP server to make a seamless material called brass_hatch: an old brass deck plate from a ship, worn bright where people step, dark brown and slightly green in the hollows, with fine scratches. The tile is 0.5 m wide.

**Walnut parquet**

> Use the matdesk MCP server to make a seamless material called walnut_parquet: a herringbone floor of dark walnut, satin varnish, small differences in tone from block to block, thin dark joints and a few dull walking marks in the varnish. The tile is 1.2 m wide.

**Sandstone wall**

> Use the matdesk MCP server to make a seamless material called sandstone_wall: a wall of large, hand-cut yellow sandstone blocks in straight courses of different lengths, chipped corners, fine layers in the stone, sandy mortar set back from the face and a little dark weathering under the ledges. The tile is 2 m wide.

**Wool blanket**

> Use the matdesk MCP server to make a seamless material called wool_blanket: a thick woven wool blanket in cream with rust red and dark green stripes, visible yarn, soft fuzz and slightly uneven threads. The stripes must meet at the edges of the tile. The tile is 0.4 m wide.

**Arabic street sign**

> Use the matdesk MCP server to make a seamless material called arabic_sign: an old blue enamel street sign with the words شارع النيل in white, a thin white border, chipped enamel with rust showing at the chips and short rust runs below them. The enamel is glossy. The tile is 0.6 m wide and holds the sign once.

Each prompt went on with the same instructions, with the material's name in place of NAME:

```text
Work until you would show it to someone, checking it with look on the sphere, tiled and up close. Fix every warning.
Keep an honest log. Read the computer's clock for the start time before your first matdesk call and for the end time after the last one. Count every version of the graph that you saved, failed attempts included.
When finished: export the maps at 2048 for blender. Then make the folder readme/NAME in the matdesk materials folder, copy the final graph into it as NAME.matdesk, and render the sphere there with the same matdesk program that your MCP server is set to run (look up its path in your MCP config and put it in place of MATDESK):
MATDESK NAME.matdesk --view sphere 1440 render.png
Write log.txt beside it with: this whole prompt, start time, end time, minutes, number of versions, which ready graphs or materials you started from, and what you think is still weak. Do not guess: write "unknown" for anything you did not measure. Leave two empty lines for me: "model:" and "thinking level:".
```

For the sign, the picture was also turned so that the words face the viewer, with `90 0 1` at the end of the command.

</details>

<details>
<summary>What the agent still found weak</summary>

- **Brass hatch:** the same dark patches and screw angles come back on every plate, and some raised treads look too evenly polished.
- **Walnut parquet:** the warmer blocks repeat visibly over a large floor, and the walking marks are easy to miss in soft light.
- **Sandstone wall:** a small pale block gives away the repeat on a wide wall, and some broken corners look rounded.
- **Wool blanket:** the fuzz is only in the maps, so no fibers stand out at the outline, and the weave is more regular than handwoven wool.
- **Arabic street sign:** some rust runs end in similar tips, and the sphere hides the border and the screws.

</details>

The letters of the sign are outlines of [Noto Naskh Arabic](THIRD_PARTY.md#lettering-in-an-example), adjusted by the agent.

### From a photo

[![Cream cable knit made of wool stitches, one flat tile and on a sphere](docs/images/agent_cable_knit.jpg)](examples/agent/cable_knit.matdesk)

Here the agent got a photo of a cream sweater and was asked to match it. It counted the stitches in the photo, then built the knit from an empty graph, without the ready `@Knit`: 48 by 48 stitches that follow the cables as they cross. The photo served only for comparison. It is not an input of the graph and is not included here.

| Material | Minutes | Versions | Started from |
| --- | --- | --- | --- |
| [Cable knit](examples/agent/cable_knit.matdesk) | 26.5 | 14 | Empty graph |

**Model:** Astra 6.3. **Thinking level:** High.

The left picture is one tile seen from the front. The agent put it together from sixteen close views of the preview. That took about three more minutes, which are not counted above.

<details>
<summary>The prompt</summary>

```text
Use the matdesk MCP server to make a seamless material called cable_knit that matches the attached photo: a cream wool cable-knit sweater.

First save the photo unchanged as references/cable_knit.png inside the matdesk materials folder. Use it only to compare with look, never as an input of the graph: the material must be fully procedural.

Study the photo before you write anything. Count the stitches across one flat rib and one cable, and the rows between two crossings, and write those counts down. Ignore the perspective, lens blur and lighting of the photo: the material is straight, evenly lit and seen from the front.

What must be right:
- Real knit structure: columns of interlocking V stitches, not a noise or a weave that looks like knitting.
- Each cable is two strands that cross in the same direction every time. The upper strand clearly passes over the lower one, which disappears under it and comes back out.
- The stitches follow the strands: they turn, stretch and pack together with the crossing. A straight knit laid over a bump is a failure.
- The flat ribs between the cables, and the deep narrow grooves with sideways purl loops at their edges.
- Rounded strands with believable height: ribs, cable and groove at clearly different depths.
- Soft wool: twisted yarn inside each stitch, fine fuzz, slight unevenness from stitch to stitch. Warm cream, darker only slightly in the gaps. No shading baked into the base color. Roughness high, metallic 0.
- Whole cables, whole crossings and whole stitches in the tile, so it repeats without a seam. Set a real tile size in meters that fits your stitch count.
- Expose at least: yarn color, fuzz amount, cable depth and unevenness.

Work in this order: the paths and heights of the strands, then the stitches along them, then the yarn and fuzz, then color and roughness. Check each stage with look before the next one. Compare flat with the photo at the same scale, and also check the sphere, tiled 3x3 and up close. Fix every warning. Do not stop at the first version that looks acceptable: list the three biggest differences from the photo, fix them, and do that at least twice.

Keep an honest log. Read the computer's clock for the start time before your first matdesk call and for the end time after the last one. Count every version you sent, refused ones included.

When finished: export the maps at 2048 for blender. Then make the folder readme/cable_knit in the matdesk materials folder and put in it:
- cable_knit.matdesk, the final graph, with any file it needs
- render.png, the sphere, made with the same matdesk program that your MCP server is set to run (look up its path in your MCP config and put it in place of MATDESK):
  MATDESK cable_knit.matdesk --view sphere 1440 render.png
- flat.png, one flat tile seen from the front, lit
- log.txt: this whole prompt, start time, end time, minutes, number of versions, your stitch counts, what you started from, and what is still weak compared with the photo. Write "unknown" for anything you did not measure. Leave two empty lines for me: "model:" and "thinking level:".

If matdesk itself lacks something you need, say exactly what in the log instead of hiding it.
```

</details>

<details>
<summary>What the agent still found weak</summary>

- The knit is more regular than the photo, above all the purl loops and the repeated bends.
- The gaps look grayer than the wool in the photo.
- The height map has one height per point, so there is no air under a crossing, and loose fibers do not stand out at the outline.
- The finest twists of the yarn soften at 2048 pixels.

</details>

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

On one computer, the same file, size and version give the same maps, however many cores do the work. Between computers a few pixels can differ by the smallest step.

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
